// SPDX-License-Identifier: EUPL-1.2
use log::{debug, error, info, warn};

use scl_lib::api_objects::{
    BootVolume, FinalizerId, Node, SclObject, SeparationContext, TargetVmStatus, TransitionInfo,
    VirtualMachine, VmStatus, Volume, VolumeStatus,
};
use scl_lib::client::{async_trait, SclClient, SclRequest};
use scl_lib::controller_utils::{ControllerBasicError, SclObjectController};
use scl_lib::LogError;

use std::time::{Duration, SystemTime};

use compute_api::api::v1::ComputeApiClient;
use compute_api::uuid::Uuid;

/// Represents an object that processes SCL events and executes hypervisor commands to transition
/// the current local state to the described target state.
pub struct VmHandler<'a> {
    scl_client: &'a SclClient,
    capi_client: &'a ComputeApiClient,
}

/// Represents the Compute API objects that should be managed or used
/// by the VM Controller for a single VM.
struct ComputeApiConfig {
    /// Represents volumes that are directly created by the VM controller.
    /// These include [`BootVolume::Local`] volumes and volumes derived from
    /// cloud-init configs from the VM. [`BootVolume::Local`] are expected
    /// to be created by the Volume Controller.
    volume_configs: Vec<(Uuid, compute_api::VolumeConfig)>,

    /// A VM config that includes all volumes (also [`BootVolume::Local`]) via their UUIDs.
    vm_config: (Uuid, compute_api::VmConfig),
}

impl ComputeApiConfig {
    /// Creates a [`ComputeApiConfig`] for am `vm`, its SC (relevant for networking options),
    /// and optionally a [`Volume`] if the `vm` has a [`BootVolume::Volume`].
    fn derive(
        sc: &SeparationContext,
        vm: &VirtualMachine,
        scl_volume: &Option<Volume>,
    ) -> Result<ComputeApiConfig, ControllerBasicError> {
        use compute_api::{LocalVolume, NetworkDevice, TapNetDevice, VolumeConfig};
        use node_lib::manager_utils::linux_networking::derive_net_ns_name;

        // Create boot volume configuration.
        let mut volumes = vec![]; // Create these volumes via Compute API if necessary.
        let mut block_devices = vec![]; // Attach all volumes to the VM.

        if let BootVolume::Local(vol) = &vm.spec.boot_volume {
            // VM-local volumes are currently created via the VM Controller.
            let config = VolumeConfig::LocalVolume(LocalVolume::RemoteImage {
                size_mib: vol.size_mib,
                url: vol.image.as_ref().to_string(),
            });
            let uuid = Uuid::new_v5(&vm.uuid(), "boot-volume".as_bytes());
            volumes.push((uuid, config));
            block_devices.push(uuid);
        };

        if let Some(scl_volume) = scl_volume {
            // SCL-Volumes are managed by the Volume Controller.
            block_devices.push(scl_volume.uuid());
        }

        // Derive cloud init volume configuration.
        if let Some(ci_config) = &vm.spec.cloud_init_config {
            let ci_vol = VolumeConfig::LocalVolume(LocalVolume::CloudInit(ci_config.clone()));
            let ci_uuid = Uuid::new_v5(&vm.uuid(), "cloud-init-volume".as_bytes());
            volumes.push((ci_uuid, ci_vol));
            block_devices.push(ci_uuid);
        };

        let network_devices = vec![NetworkDevice::Tap(TapNetDevice {
            name: vm.spec.network_device_name.clone(),
            netns: Some(derive_net_ns_name(sc)),
        })];

        Ok(ComputeApiConfig {
            volume_configs: volumes,
            vm_config: (
                vm.uuid(),
                compute_api::VmConfig {
                    vcpu: vm.spec.resources.vcpu as u32,
                    memory_mb: vm.spec.resources.ram_mib,
                    block_devices,
                    network_devices,
                },
            ),
        })
    }
}

impl<'a> VmHandler<'a> {
    /// Creates and returns a new [VmHandler] instance.
    pub fn new(scl_client: &'a SclClient, capi_client: &'a ComputeApiClient) -> Self {
        VmHandler {
            scl_client,
            capi_client,
        }
    }

    fn update_transition_info_on_error(
        mut vm: VirtualMachine,
        err: impl std::error::Error,
    ) -> VirtualMachine {
        let mut previous_vm_state = vm.status.clone();
        // To prevent infinite recursion of VmStatus in `previous_vm_state` the `transition_info` field is cleared.
        if let Some(c) = previous_vm_state.condition_mut() {
            c.transition_info = None;
        };

        // Update the transition_info field, if the condition is not None.
        if let Some(condition) = vm.status.condition_mut() {
            condition.transition_info = Some(TransitionInfo {
                transition_time: SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap_or(Duration::from_secs(0)) // Wrong system time, set 0 as fallback.
                    .as_secs(),
                previous_vm_state: format!("{:?}", previous_vm_state),
                error_description: err.to_string(),
            });
        };

        vm
    }

    /// Processes a single VM and sends the result to the SCL API.
    async fn process(&self, vm: VirtualMachine) -> Result<(), ControllerBasicError> {
        debug!("Processing VM: {:?}", &vm);
        // Check if the VM is ready to process, return if not.
        use VmStatus::*;
        match &vm.status {
            Prepared(_) | Running(_) | Paused(_) | Stopped(_) | Error(_) => {
                debug!("VM is ready to process.");
            }
            _ => {
                info!("VM resources are not prepared.");
                return Ok(());
            }
        }
        // Obtain compute node.
        let node_name = &vm.status.condition().unwrap().assigned_node;
        let node_req = SclRequest::new().obj_name(node_name);
        let node: Node = self.scl_client.show(&node_req).await?;

        // Obtain separation context.
        let sc_req = SclRequest::new().obj_name(&vm.separation_context);
        let sc: SeparationContext = self.scl_client.show(&sc_req).await?;

        // Obtain SCL-managed volume for its UUID and status.
        let scl_volume: Option<Volume> = match &vm.spec.boot_volume {
            BootVolume::Volume(ref vol) => {
                let vol_req = SclRequest::<Volume>::new()
                    .sc(&vm.separation_context)
                    .obj_name(vol);
                let vol = self.scl_client.show(&vol_req).await.map_err(|e| {
                    error!("Failed to retrieve the volume from the SCL API: {}", e);
                    e
                })?;
                Some(vol)
            }
            _ => None,
        };

        // Derive Compute API configs that are relevant for this VM.
        let ca_config = ComputeApiConfig::derive(&sc, &vm, &scl_volume)?;

        if Self::is_to_be_deleted(&vm) {
            let vm =
                VmHandler::exec_vm_delete(self.capi_client, &node, vm.clone(), &ca_config).await?;
            self.scl_client
                .update(
                    &SclRequest::<VirtualMachine>::new()
                        .obj_name(vm.name())
                        .sc(&vm.separation_context)
                        .body(&vm),
                )
                .await?;
            return Ok(());
        }

        // Return if the VmStatus is Error.
        if let VmStatus::Error(e) = &vm.status {
            info!("The VM is in an unrecoverable error state: {:?}", e);
            return Ok(());
        };

        // Check BootVolume status.
        if let Some(v) = scl_volume {
            if v.status != VolumeStatus::Active {
                warn!("BootVolume {} is not active.", v.name());
                return Ok(());
            }
        }

        if let Some(vm) = {
            Self::exec_vm_update(self.capi_client, &node, vm.clone(), ca_config)
                .await
                .log_err()
                // If an error occurs during the execution of the actions, the VmStatus must be
                // updated to reflect the error.
                .unwrap_or_else(|e| Some(Self::update_transition_info_on_error(vm, e)))
        } {
            self.scl_client
                .update(
                    &SclRequest::<VirtualMachine>::new()
                        .obj_name(vm.name())
                        .sc(&vm.separation_context)
                        .body(&vm),
                )
                .await?;
        }

        Ok(())
    }

    fn is_to_be_deleted(vm: &VirtualMachine) -> bool {
        match &vm.metadata().deletion_mark {
            // VM is marked for deletion.
            Some(dm) if dm.finalizers.next_finalizer() == Some(&FinalizerId::RemoveVm) => true,
            // VM is marked for deletion, but it is not the VM controller's turn yet.
            Some(_) => false,
            // DeletionMark is not set.
            None => false,
        }
    }

    async fn exec_vm_delete(
        capi: &ComputeApiClient,
        node: &Node,
        mut vm: VirtualMachine,
        ca_config: &ComputeApiConfig,
    ) -> Result<VirtualMachine, ControllerBasicError> {
        if Self::is_to_be_deleted(&vm) {
            let node_url = node.node_api.url.as_ref();
            let uuid = vm.uuid();
            let _ = capi.stop_vm(node_url, &uuid).await.log_err();
            capi.delete_vm(node_url, &uuid).await?;

            // Remove any volumes managed by th VM controller (excludes BootVolume::Volume).
            for (volume_uuid, _) in &ca_config.volume_configs {
                let _ = capi.delete_volume(node_url, volume_uuid).await.log_err();
            }

            // Remove the uppermost Finalizer.
            vm.metadata_mut()
                .deletion_mark
                .as_mut()
                .and_then(|dm| dm.finalizers.take_next_finalizer());
            Ok(vm)
        } else {
            error!("exec_delete() was called, but the VM is not marked for deletion.");
            Err(ControllerBasicError::Application)
        }
    }

    /// Compares the desired state with the current local state, derives actions from it, executes
    /// them by calling the ComputeAPI, and returns an updated VirtualMachine object or None if it
    /// has not been changed.
    async fn exec_vm_update(
        capi: &ComputeApiClient,
        node: &Node,
        mut vm: VirtualMachine,
        ComputeApiConfig {
            volume_configs,
            vm_config,
        }: ComputeApiConfig,
    ) -> Result<Option<VirtualMachine>, ControllerBasicError> {
        debug!("Derive and execute actions.");
        if matches!(vm.status, VmStatus::NotAssigned(_) | VmStatus::Scheduled(_)) {
            return Err(ControllerBasicError::Application);
        }
        let node_url = node.node_api.url.as_ref();

        // Create volumes if necessary.
        for (volume_uuid, volume_config) in volume_configs {
            match capi.get_volume(node_url, &volume_uuid).await.ok() {
                None => {
                    debug!("Volume does not exist -> CREATE.");
                    capi.create_volume_with_uuid(node_url, &volume_uuid, &volume_config)
                        .await?
                }
                Some(_) => {
                    debug!("Volume exists -> NOP.");
                }
            };
        }

        // Mutate the VM status by calling the ComputeAPI and return the updated status of the VM.
        let capi_vm_status = {
            let uuid = vm_config.0;
            // Query the current VM status of the ComputeAPI.
            let vm_status = capi.get_vm(node_url, &uuid).await.map(|vm| vm.status).ok();

            // Perform actions based on the difference between the actual ComputeAPI status and the SCLAPI target status.
            use compute_api::VmStatus::*;
            match (vm_status, &vm.spec.target_state) {
                (None, TargetVmStatus::Stopped) => {
                    debug!("Non-existent -> Stopped : CREATE.");
                    capi.create_vm_with_uuid(node_url, &uuid, &vm_config.1)
                        .await?
                }
                // Non-existent -> Running : CREATE & START.
                (None, TargetVmStatus::Running) => {
                    debug!("Non-existent -> Running : CREATE & START.");
                    capi.create_vm_with_uuid(node_url, &uuid, &vm_config.1)
                        .await?;
                    capi.start_vm(node_url, &uuid).await?
                }
                (Some(Stopped), TargetVmStatus::Running) => {
                    debug!("Stopped -> Running : START.");
                    capi.start_vm(node_url, &uuid).await?
                }
                (Some(Running), TargetVmStatus::Stopped) => {
                    debug!("Running -> Stopped : STOP.");
                    capi.stop_vm(node_url, &uuid).await?
                }
                (Some(Running), TargetVmStatus::Running) => {
                    debug!("Running -> Running : NOP.");
                }
                (Some(Stopped), TargetVmStatus::Stopped) => {
                    debug!("Running -> Running : NOP.");
                }
                (Some(Failed), _) => {
                    debug!("Failed -> _ : NOP.");
                }
                // Any other state transition is invalid
                (local, target) => {
                    error!("Invalid state transition: {:?} -> {:?}", local, target);
                    return Err(ControllerBasicError::Application);
                }
            };
            // Query and return the VM status of the ComputeAPI.
            capi.get_vm(node_url, &uuid).await.ok().map(|e| e.status)
        };

        // Updates the VmStatus of the SCL VM object if it differs from the VmStatus of the ComputeAPI.
        match capi_vm_status {
            Some(compute_api::VmStatus::Running) if !matches!(vm.status, VmStatus::Running(_)) => {
                debug!("ComputeAPI VmStatus is Running but SCL API VmStatus is not : UPDATE.");
                vm.status = VmStatus::Running(vm.status.condition().unwrap().clone())
            }
            Some(compute_api::VmStatus::Stopped) if !matches!(vm.status, VmStatus::Stopped(_)) => {
                debug!("ComputeAPI VmStatus is Stopped but SCL API VmStatus is not : UPDATE.");
                vm.status = VmStatus::Stopped(vm.status.condition().unwrap().clone());
            }
            Some(compute_api::VmStatus::Failed) if !matches!(vm.status, VmStatus::Error(_)) => {
                debug!("ComputeAPI VmStatus is Failed but SCL API VmStatus is not : UPDATE.");
                vm.status = VmStatus::Error(vm.status.condition().unwrap().clone());
            }
            _ => {
                debug!("VmStatus has not been changed : NOP");
                return Ok(None);
            }
        };

        Ok(Some(vm))
    }
}

#[async_trait]
impl<'a> SclObjectController<SeparationContext> for VmHandler<'a> {
    fn client(&self) -> &SclClient {
        self.scl_client
    }

    async fn synchronize_all(&self) -> Result<(), ControllerBasicError> {
        debug!("Perform a full synchronisation by processing all VMs.");
        let vms: Vec<VirtualMachine> = self.scl_client.list(&SclRequest::new()).await.log_err()?;
        for vm in vms {
            self.process(vm).await.log_err()?;
        }
        Ok(())
    }
}
