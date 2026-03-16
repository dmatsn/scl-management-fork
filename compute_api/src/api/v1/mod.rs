// SPDX-License-Identifier: EUPL-1.2
mod client;
mod vms;
mod volumes;

use axum::extract::FromRef;
use node_lib::aide_helpers::router::RouterType;
use std::collections::HashSet;
use tracing::log::{error, info, warn};
use uuid::Uuid;

// False positive: ComputeApiClient is used in the VM controller.
#[allow(unused_imports)]
pub use client::ComputeApiClient;
pub use vms::HypervisorState;

use crate::api::config;
use crate::dto::{TargetVmStatus, VolumeVmUsage};
use crate::hypervisors::CloudHypervisor;
use crate::volumes::VolumeManager;

/// Contains all relevant information required by the router.
#[derive(Clone, FromRef)]
pub struct AppState {
    /// State required for communication with the hypervisor backend.
    pub hypervisor: HypervisorState,

    /// State required for safely managing volumes.
    pub volume_manager: VolumeManager,
}

impl AppState {
    /// Creates and returns a AppState based on a [`config::Config`].
    pub fn from_config(config: &config::Config) -> Self {
        let volume_manager = VolumeManager::new(config.volume_data_dir.as_path());
        let hypervisor = std::sync::Arc::new(CloudHypervisor::new(
            &config.cloud_hypervisor,
            volume_manager.clone(),
        ));

        Self {
            hypervisor,
            volume_manager,
        }
    }

    /// Validates the persistent data and starts VMs as configured.
    pub async fn init(&self) -> Result<(), String> {
        self.validate_persistent_state().await?;
        self.start_vms_according_to_configuration().await
    }

    async fn start_vms_according_to_configuration(&self) -> Result<(), String> {
        info!("Starting VMs that are supposed to run");
        let uuids: Vec<Uuid> = self.hypervisor.vm_list().await?;
        for uuid in uuids {
            let vm = self.hypervisor.vm_status(&uuid).await?;
            if let TargetVmStatus::Running = vm.config.target_state {
                info!("Starting VM {}", &uuid);
                self.hypervisor.vm_start(&uuid).await?;
            }
        }

        Ok(())
    }

    /// Runs various integrity checks.
    ///
    /// Checks include:
    /// - Volumes must point to existing VMs,
    /// - VMs must point to existing volumes, and
    /// - persistent data can be parsed without issues.
    async fn validate_persistent_state(&self) -> Result<(), String> {
        info!("Checking integrity of persistent state");

        let mut errors = false; // Report as many errors as possible later.
        let vols: HashSet<Uuid> = self
            .volume_manager
            .get_volumes_uuid()
            .await?
            .into_iter()
            .collect();
        let vms: HashSet<Uuid> = self.hypervisor.vm_list().await?.into_iter().collect();

        // Check that volumes point to existing VMs.
        let mut invalid_vols = vec![];
        for vol_uuid in vols.iter() {
            let vol = self.volume_manager.get_volume(vol_uuid).await?;
            if let VolumeVmUsage::UsedByVm(vm_uuid) = vol.status.vm_usage {
                if !vms.contains(&vm_uuid) {
                    // The referenced VM does not exist.
                    invalid_vols.push(vol_uuid);
                }

                let vm = self.hypervisor.vm_status(&vm_uuid).await?;
                if !vm.config.block_devices.contains(vol_uuid) {
                    // This can happen during live VM updates if the service unexpectedly crashes:
                    // Unused volumes get only released after all other update were performed.
                    warn!(
                        "Volume {} is associated with VM {}, even though the VM does not use it",
                        vol_uuid, vm_uuid
                    );

                    /*
                    // TODO expose our CloudHypervisor directly (not the trait)?
                    if vm.status == VmStatus::Stopped && self.hypervisor.redeploy_vms_on_start {
                        // Only safe if:
                        // - the VMM is stopped OR
                        // - vm.delete was / will be called before the next start.
                        warn!("Releasing volume {} ", vol_uuid);
                        self.volume_manager
                            .free_volumes(&vec![vol_uuid.clone()])
                            .await?
                    }
                    */
                }
            }
        }

        // Check that VMs use valid volumes.
        let mut invalid_vms = vec![];
        for vm_uuid in vms.iter() {
            let vm = self.hypervisor.vm_status(vm_uuid).await?;
            for vol_uuid in vm.config.block_devices {
                if !vols.contains(&vol_uuid) {
                    invalid_vms.push(vm_uuid)
                }
            }
        }

        // Log invalid UUIDs.
        let report =
            |uuids: Vec<&Uuid>, errors: &mut bool, name: &'static str, other_name: &'static str| {
                if !uuids.is_empty() {
                    *errors = true;
                    let joined = uuids
                        .iter()
                        .map(|u| u.to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    error!("These {} point to invalid {}: {}", name, other_name, joined);
                }
            };

        report(invalid_vols, &mut errors, "volumes", "VMs");
        report(invalid_vms, &mut errors, "VMs", "volumes");

        if errors {
            Err("Persistent state has integrity issues!".to_string())
        } else {
            Ok(())
        }
    }
}

/// Returns a [`RouterType`] object containing all `/compute/v1` endpoints.
pub fn router(app_state: AppState) -> RouterType<()> {
    let router = RouterType::new()
        .merge(vms::router())
        .merge(volumes::router())
        .with_state(app_state);

    RouterType::<()>::new().nest("/compute/v1/", router)
}
