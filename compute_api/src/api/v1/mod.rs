// SPDX-License-Identifier: EUPL-1.2
mod client;
mod vms;
mod volumes;

use axum::extract::FromRef;
use node_lib::aide_helpers::router::RouterType;

// False positive: ComputeApiClient is used in the VM controller.
#[allow(unused_imports)]
pub use client::ComputeApiClient;
pub use vms::HypervisorState;

use crate::api::config;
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
    /// Creates and returns a AppState based on a [config::Config].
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
}

/// Returns a [RouterType] object containing all `/compute/v1` endpoints.
pub fn router(config: &config::Config) -> RouterType<()> {
    let vm_router = RouterType::new()
        .merge(vms::router())
        .merge(volumes::router())
        .with_state(AppState::from_config(config));

    RouterType::<()>::new().nest("/compute/v1/", vm_router)
}
