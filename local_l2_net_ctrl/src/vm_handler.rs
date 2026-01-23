// SPDX-License-Identifier: EUPL-1.2
use log::{error, info, warn};

use node_lib::client::node_l2_net_api::NodeL2NetApi;
use node_lib::client::NodeClient;
use node_lib::manager_utils::linux_networking::derive_bridge_name;

use scl_lib::api_objects::{
    FinalizerId, Node, SclObject, SeparationContext, VirtualMachine, VlanTag, VmStatus,
};
use scl_lib::client::{async_trait, SclClient, SclRequest};
use scl_lib::controller_utils::{remove_finalizer, ControllerBasicError, SclObjectController};

use crate::error::L2CtrlError;
use crate::node_state::RemoteNodeLocalState;

async fn mark_vm_as_ready(
    scl_client: &SclClient,
    mut vm: VirtualMachine,
) -> Result<(), L2CtrlError> {
    if let VmStatus::Scheduled(mut cond) = vm.status {
        cond.transition_info = None;
        vm.status = VmStatus::Prepared(cond);
        let req = SclRequest::new()
            .sc(vm.separation_context.as_str())
            .obj_name(vm.name().as_str())
            .body(&vm);
        scl_client
            .update(&req)
            .await
            .map_err(|e| L2CtrlError::Controller(e.into()))
    } else {
        Err(L2CtrlError::Controller(ControllerBasicError::Application))
    }
}

// TODO fix abstraction level of the functions, see #437.
impl RemoteNodeLocalState {
    fn has_default_bridge(&self) -> bool {
        let ref_br_name = derive_bridge_name(&self.sc);
        match &self.net_ns_state {
            Some(state) => state.bridges.iter().any(|br_name| br_name == &ref_br_name),
            None => false,
        }
    }

    fn has_tap_for(&self, vm: &VirtualMachine) -> bool {
        let ref_tap_name = &vm.spec.network_device_name;
        match &self.net_ns_state {
            Some(state) => {
                // The tap device must exist AND be linked to the bridge.
                state
                    .taps
                    .iter()
                    .any(|tap| tap.name == *ref_tap_name && tap.master.is_some())
            }
            None => false,
        }
    }

    fn has_linked_tap_for(&self, vm: &VirtualMachine) -> bool {
        let ref_br_name = derive_bridge_name(&self.sc);
        let ref_tap_name = &vm.spec.network_device_name;
        match &self.net_ns_state {
            Some(state) => state.taps.iter().any(|tap| {
                tap.name == *ref_tap_name && tap.master == Some(ref_br_name.to_string())
            }),
            None => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum DesiredState {
    /// Implies that the tap device is linked to the SC specific bridge and the VM object
    /// is at least in the [VmStatus::Prepared].
    TapDeviceExists,

    /// Do not change anything.
    AsIs,

    /// Remove all local state associated with the VM.
    NothingExists,
}

#[derive(Clone, Debug, PartialEq)]
enum Action {
    CreateTapDevice { vlan_tag: VlanTag, tap_name: String },
    MarkVirtualMachineAsReady { vm: VirtualMachine },
    RemoveTapDevice { vlan_tag: VlanTag, tap_name: String },
    RemoveFinalizer { vm: VirtualMachine },
}

pub struct VmHandler {
    scl_client: SclClient,
    node_client: NodeClient<NodeL2NetApi>,
}

impl VmHandler {
    pub fn new(scl_client: &SclClient, node_client: &NodeClient<NodeL2NetApi>) -> Self {
        Self {
            scl_client: scl_client.clone(),
            node_client: node_client.clone(),
        }
    }

    async fn process(&self, vm: VirtualMachine, sc: &SeparationContext, node: &Node) {
        info!("Processing VM {:?}", &vm);

        let target_url = &node.nic_api.url;
        info!(">> Target node:  {:?}", &target_url);

        match Self::derive_and_implement_actions(sc, node, &vm, &self.scl_client, &self.node_client)
            .await
        {
            Ok(_) => info!(
                ">> Successfully processed action on node: {:?}",
                &target_url
            ),
            Err(e) => error!("ERROR: {}", e),
        }

        info!("Finished processing VM {:?}", &vm);
    }

    async fn derive_and_implement_actions(
        sc: &SeparationContext,
        node: &Node,
        vm: &VirtualMachine,
        scl_client: &SclClient,
        node_client: &NodeClient<NodeL2NetApi>,
    ) -> Result<(), L2CtrlError> {
        let node_url = node.nic_api.url.as_ref();

        let local_state = RemoteNodeLocalState::current(node_client, node_url, sc).await?;
        info!(">> Collected local state: {:#?}", &local_state);

        let desired = Self::derive_desired_state(vm);
        info!(">> Derived desired state: {:?}", &desired);

        let actions = Self::derive_actions(vm, sc, &desired, &local_state);
        info!(">> Derived actions: {:?}", &actions);

        Self::implement_actions(scl_client, node_client, node_url, actions).await?;
        Ok(())
    }

    fn derive_desired_state(vm: &VirtualMachine) -> DesiredState {
        let m = vm.metadata();

        if let Some(dm) = &m.deletion_mark {
            // Object is undergoing deletion.
            return if matches!(
                dm.finalizers.next_finalizer(),
                Some(FinalizerId::CleanUpNetworkInfrastructure)
            ) {
                DesiredState::NothingExists
            } else {
                DesiredState::AsIs
            };
        }

        use VmStatus::*;
        match vm.status {
            Scheduled(_) | Prepared(_) | Running(_) | Stopped(_) | Paused(_) => {
                DesiredState::TapDeviceExists
            }

            // Even though scheduling does not matter in the Single Node Setup, we want
            // predictable behavior.
            NotAssigned(_) => DesiredState::AsIs,
            // Don't change anything if the VM is is error state.
            Error(_) => DesiredState::AsIs,
        }
    }

    fn derive_actions(
        vm: &VirtualMachine,
        sc: &SeparationContext,
        desired_state: &DesiredState,
        local_state: &RemoteNodeLocalState,
    ) -> Vec<Action> {
        let tap_name = &vm.spec.network_device_name;

        use Action::*;
        use DesiredState::*;
        let mut actions = match desired_state {
            // Don't do anything if the VLAN does not exist (another controller has to take action).
            TapDeviceExists if !local_state.has_default_bridge() => {
                vec![]
            }
            // Don't do anything if the tap device is already existing.
            TapDeviceExists if local_state.has_linked_tap_for(vm) => {
                vec![]
            }
            // Create the tap device otherwise.
            TapDeviceExists => {
                vec![CreateTapDevice {
                    vlan_tag: sc.vlan_tag.clone(),
                    tap_name: tap_name.to_string(),
                }]
            }
            AsIs => vec![],
            NothingExists if local_state.has_tap_for(vm) => vec![
                RemoveTapDevice {
                    vlan_tag: sc.vlan_tag.clone(),
                    tap_name: tap_name.clone(),
                },
                RemoveFinalizer { vm: vm.clone() },
            ],
            NothingExists => vec![RemoveFinalizer { vm: vm.clone() }],
        };

        if matches!(desired_state, TapDeviceExists)
            && matches!(vm.status, VmStatus::Scheduled(_))
            && local_state.has_default_bridge()
        {
            actions.push(MarkVirtualMachineAsReady { vm: vm.clone() })
        }

        actions
    }

    async fn implement_actions(
        client: &SclClient,
        node_client: &NodeClient<NodeL2NetApi>,
        node_url: &str,
        actions: Vec<Action>,
    ) -> Result<(), L2CtrlError> {
        for action in actions {
            use Action::*;
            match action {
                CreateTapDevice { vlan_tag, tap_name } => {
                    node_client
                        .api
                        .create_tap_device(node_url, &vlan_tag, &tap_name)
                        .await?;
                }
                MarkVirtualMachineAsReady { vm } => {
                    mark_vm_as_ready(client, vm).await?;
                }
                RemoveTapDevice { vlan_tag, tap_name } => {
                    node_client
                        .api
                        .delete_tap_device(node_url, &vlan_tag, &tap_name)
                        .await?;
                }
                RemoveFinalizer { vm } => {
                    remove_finalizer(client, vm, FinalizerId::CleanUpNetworkInfrastructure).await?
                }
            }
        }

        Ok(())
    }
}

#[async_trait]
impl SclObjectController<VirtualMachine> for VmHandler {
    fn client(&self) -> &SclClient {
        &self.scl_client
    }

    async fn synchronize_all(&self) -> Result<(), ControllerBasicError> {
        for vm in self
            .scl_client
            .list::<VirtualMachine>(&SclRequest::new())
            .await?
        {
            match vm.status.condition() {
                Some(vm_condition) => {
                    let node: Node = self
                        .client()
                        .show(&SclRequest::new().obj_name(&vm_condition.assigned_node))
                        .await?;

                    let sc_req = SclRequest::new().obj_name(vm.separation_context.as_str());
                    let sc = self.scl_client.show::<SeparationContext>(&sc_req).await?;

                    self.process(vm, &sc, &node).await
                }
                None => {
                    warn!("VM has NOT been assigned yet. Skip processing.")
                }
            }
        }

        Ok(())
    }
}
