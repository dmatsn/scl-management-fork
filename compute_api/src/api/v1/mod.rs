// SPDX-License-Identifier: GPL-2.0-only
mod client;
mod vms;

use axum::extract::FromRef;
use node_lib::aide_helpers::router::RouterType;

// False positive: ComputeApiClient is used in the VM controller.
#[allow(unused_imports)]
pub use client::ComputeApiClient;
pub use vms::HypervisorState;

use crate::api::config;
use crate::hypervisors::CloudHypervisor;

/// Contains all relevant information required by the router.
#[derive(Clone, FromRef)]
pub struct AppState {
    /// State required for communication with the hypervisor backend.
    pub hypervisor: HypervisorState,
}

impl AppState {
    /// Creates and returns a AppState based on a [config::Config].
    pub fn from_config(config: &config::Config) -> Self {
        let hypervisor =
            std::sync::Arc::new(CloudHypervisor::from_config(&config.cloud_hypervisor));

        Self { hypervisor }
    }
}

/// Returns a [RouterType] object containing all `/compute/v1` endpoints.
pub fn router(config: &config::Config) -> RouterType<()> {
    let vm_router = RouterType::new()
        .merge(vms::router())
        .with_state(AppState::from_config(config));

    RouterType::<()>::new().nest("/compute/v1/", vm_router)
}
