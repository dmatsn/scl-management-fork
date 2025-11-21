// SPDX-License-Identifier: GPL-2.0-only
use log::{error, info};

use scl_lib::api_objects::{
    Node, NotAssignedStatus, Resources, SclName, TransitionInfo, VirtualMachine, VmCondition,
    VmStatus,
};
use scl_lib::client::{async_trait, SclClient, SclRequest};
use scl_lib::controller_utils::{ControllerBasicError, SclObjectController};

use std::time::{SystemTime, UNIX_EPOCH};

/// Composite of a [Node] with information about its free resources.
#[derive(PartialEq, Debug)]
struct NodeUtilization {
    node: Node,
    free_vcpu: u16,
    free_ram_mib: u32,
}

/// Processes VMs and attempts scheduling for unassigned VMs.
pub struct VmHandler<'a> {
    client: &'a SclClient,
}

impl<'a> VmHandler<'a> {
    pub fn new(client: &'a SclClient) -> Self {
        Self { client }
    }

    async fn fetch_all_nodes_with_associated_vms(
        &self,
    ) -> Result<Vec<(Node, Vec<VirtualMachine>)>, ControllerBasicError> {
        let nodes: Vec<Node> = self.client.list(&SclRequest::new()).await?;
        let mut result = Vec::with_capacity(nodes.len());
        for node in nodes {
            let vms: Vec<VirtualMachine> = self
                .client
                .list(&SclRequest::new().query(&[("node", node.metadata.name())]))
                .await?;
            result.push((node, vms))
        }

        Ok(result)
    }

    /// Calculates the remaining, not assigned resources for every element of the
    /// input vector. Overbooked nodes are excluded from the result.
    fn calculate_node_utilization(input: Vec<(Node, Vec<VirtualMachine>)>) -> Vec<NodeUtilization> {
        let mut utilization: Vec<NodeUtilization> = Vec::with_capacity(input.len());
        'outer: for (node, vms) in input {
            let mut free_vcpu = node.resources.vcpu;
            let mut free_ram_mib = node.resources.ram_mib;

            // Subtract the VM resources from the total node resources.
            for vm in vms {
                match (
                    free_vcpu.checked_sub(vm.spec.resources.vcpu),
                    free_ram_mib.checked_sub(vm.spec.resources.ram_mib),
                ) {
                    (None, _) | (_, None) => {
                        // Do not consider this node for scheduling.
                        error!(
                            "ERROR: Overbooking detected for node: {}",
                            node.metadata.name
                        );
                        continue 'outer;
                    }
                    (Some(vcpu), Some(ram)) => {
                        free_vcpu = vcpu;
                        free_ram_mib = ram;
                    }
                }
            }

            utilization.push(NodeUtilization {
                node,
                free_vcpu,
                free_ram_mib,
            });
        }

        utilization
    }

    /// Returns the [SclName] of the first [Node] with sufficient free resources to run the provided
    /// `vm`.
    fn select_first_fitting_node(
        vm: &VirtualMachine,
        utilization: &[NodeUtilization],
    ) -> Option<SclName> {
        utilization
            .iter()
            .find(|u| {
                vm.spec.resources.vcpu <= u.free_vcpu && vm.spec.resources.ram_mib <= u.free_ram_mib
            })
            .map(|u| u.node.metadata.name.clone())
    }

    /// Sets the selected node as assigned node or [NotAssignedStatus::InsufficientResources] status.
    fn prepare_vm_status_update(vm: &mut VirtualMachine, selected_node: Option<SclName>) {
        vm.status = match selected_node {
            Some(node) => VmStatus::Scheduled(VmCondition {
                assigned_node: node,
                reserved_resources: Resources {
                    vcpu: vm.spec.resources.vcpu,
                    ram_mib: vm.spec.resources.ram_mib,
                },
                transition_info: Some(TransitionInfo {
                    transition_time: SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap()
                        .as_secs(),
                    previous_vm_state: format!("{:?}", vm.status),
                    error_description: "".into(),
                }),
            }),
            None => {
                info!("No suitable node found for the VM!");
                VmStatus::NotAssigned(NotAssignedStatus::InsufficientResources)
            }
        };
    }

    /// Attempts to store the `vm` object via the SCL API.
    async fn store_scheduling_decision(
        &self,
        vm: VirtualMachine,
    ) -> Result<(), ControllerBasicError> {
        self.client
            .update(
                &SclRequest::new()
                    .obj_name(vm.metadata.name())
                    .sc(&vm.separation_context)
                    .body(&vm),
            )
            .await
            .map_err(|e| e.into())
    }

    /// Perform First-Fit scheduling for VMs.
    async fn process(&self, mut vm: VirtualMachine) -> Result<(), ControllerBasicError> {
        if matches!(vm.status, VmStatus::NotAssigned(_)) {
            let nodes_and_vms = self.fetch_all_nodes_with_associated_vms().await?;
            let utilization = Self::calculate_node_utilization(nodes_and_vms);
            let decision = Self::select_first_fitting_node(&vm, &utilization);
            Self::prepare_vm_status_update(&mut vm, decision);
            self.store_scheduling_decision(vm).await
        } else {
            Ok(())
        }
    }
}

#[async_trait]
impl<'a> SclObjectController<VirtualMachine> for VmHandler<'a> {
    fn client(&self) -> &SclClient {
        self.client
    }

    async fn synchronize_all(&self) -> Result<(), ControllerBasicError> {
        for vm in self.client.list(&SclRequest::new()).await? {
            self.process(vm).await?
        }

        Ok(())
    }
}

#[cfg(test)]
mod test {
    use super::{NodeUtilization, VmHandler};
    use scl_lib::api_objects::{
        BootVolume, Endpoint, MetaData, Node, NotAssignedStatus, Resources, SclName, Url,
        VirtualMachine, VmCondition, VmSpec, VmStatus,
    };

    fn example_node(name: &str) -> Node {
        Node {
            metadata: MetaData::new(SclName::try_from(name).unwrap()),
            resources: Resources {
                vcpu: 10,
                ram_mib: 10,
            },
            node_api: Endpoint {
                url: Url::try_from("http://1.2.3.4").unwrap(),
                version: 0,
            },
            nic_api: Endpoint {
                url: Url::try_from("http://5.6.7.8").unwrap(),
                version: 0,
            },
            status: Default::default(),
        }
    }

    fn example_vm() -> VirtualMachine {
        VirtualMachine {
            metadata: MetaData::new(SclName::try_from("example").unwrap()),
            separation_context: SclName::try_from("example").unwrap(),
            spec: VmSpec {
                resources: Resources {
                    vcpu: 4,
                    ram_mib: 4,
                },
                target_state: Default::default(),
                boot_volume: BootVolume::Volume(SclName::try_from("example").unwrap()),
                network_device_name: "tapvm".to_string(),
                cloud_init_config: None,
            },
            status: VmStatus::Running(VmCondition {
                reserved_resources: Default::default(), // Should we use this instead? :/
                assigned_node: SclName::try_from("example").unwrap(),
                transition_info: None,
            }),
        }
    }

    #[test]
    fn test_calculate_node_utilization() {
        let node = example_node("example");

        let r = VmHandler::calculate_node_utilization(vec![(node.clone(), vec![])]);
        assert_eq!(
            r,
            vec![NodeUtilization {
                node: node.clone(),
                free_vcpu: node.resources.vcpu,
                free_ram_mib: node.resources.ram_mib,
            }]
        );

        let vm1 = example_vm();

        let r = VmHandler::calculate_node_utilization(vec![(
            node.clone(),
            vec![vm1.clone(), vm1.clone()],
        )]);
        assert_eq!(
            r,
            vec![NodeUtilization {
                node: node.clone(),
                free_vcpu: 2,
                free_ram_mib: 2,
            }]
        );

        let r = VmHandler::calculate_node_utilization(vec![(
            node,
            vec![vm1.clone(), vm1.clone(), vm1],
        )]);
        assert_eq!(r, vec![]);
    }

    #[test]
    fn test_select_first_fitting_node() {
        let nodes = vec![
            NodeUtilization {
                node: example_node("node-1"),
                free_vcpu: 10,
                free_ram_mib: 10,
            },
            NodeUtilization {
                node: example_node("node-2"),
                free_vcpu: 10,
                free_ram_mib: 10,
            },
        ];

        let mut vm = example_vm();
        let r = VmHandler::select_first_fitting_node(&vm, &nodes);
        assert_eq!(r.as_ref(), nodes.first().map(|n| &n.node.metadata.name));

        vm.spec.resources.ram_mib = 9000;
        vm.spec.resources.vcpu = 9000;
        assert!(VmHandler::select_first_fitting_node(&vm, &nodes).is_none());
    }

    #[test]
    fn test_prepare_vm_status_update() {
        let mut vm = example_vm();
        vm.status = VmStatus::default();

        VmHandler::prepare_vm_status_update(&mut vm, None);
        assert_eq!(
            vm.status,
            VmStatus::NotAssigned(NotAssignedStatus::InsufficientResources)
        );

        let node_name = SclName::try_from("example").unwrap();
        VmHandler::prepare_vm_status_update(&mut vm, Some(node_name.clone()));
        assert!(
            matches!(vm.status, VmStatus::Scheduled(VmCondition { assigned_node, .. }) if assigned_node == node_name)
        );
    }
}
