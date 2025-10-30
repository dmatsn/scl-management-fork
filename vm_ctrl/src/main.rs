// SPDX-License-Identifier: GPL-2.0-only
mod config;
mod event_handler;

use compute_api::api::v1::ComputeApiClient;

use figment::{
    providers::{Env, Format, Serialized, Toml},
    Figment, Profile,
};

use scl_lib::api_objects::{Controller, ControllerKind, SclName};
use scl_lib::client::{reqwest_client, SclClient};
use scl_lib::controller_utils::{heartbeat, SclObjectController};

use serde::{Deserialize, Serialize};

use simple_logger::SimpleLogger;

use tokio::time;

use crate::config::Config as ControllerConfig;
use crate::event_handler::VmHandler;

/// Run-time configuration of the SVP-C VM Controller.
#[derive(Debug, Default, Deserialize, Serialize)]
pub struct Config {
    /// General run-time configuration of the VM controller.
    #[serde(flatten)]
    pub controller_config: ControllerConfig,
}

/// Returns the Compute API VM Controller run-time configuration. Considers
/// `config/compute_api_vm_ctrl.toml`, environment variables prefixed with
/// `SCL_COMPUTE_API_VM_CTRL_` and falls back to [Default] values.
pub fn initialize_configuration() -> Config {
    Figment::new()
        .merge(Serialized::defaults(Config::default()))
        .merge(Toml::file("config/vm_ctrl.toml").nested())
        .merge(Env::prefixed("SCL_VM_CTRL_").global())
        .select(Profile::from_env_or("SCL_VM_CTLR_PROFILE", "default"))
        .extract()
        .expect("Invalid config file")
}

#[tokio::main]
async fn main() {
    let config = initialize_configuration();

    SimpleLogger::new()
        .with_level(config.controller_config.log_level)
        .init()
        .expect("Failed to initialize logger");

    let tls_config = config
        .controller_config
        .tls
        .map(|c| c.read_files().expect("Failed to read TLS configuration"));

    let ctrl = Controller::new(
        SclName::try_from(config.controller_config.name).expect("Invalid controller name"),
        ControllerKind::VmController,
    );

    let scl_client = {
        let reqwest_client = reqwest_client(None, tls_config.as_ref())
            .expect("Failed to instantiate reqwest::Client.");
        SclClient::new(config.controller_config.api_url.clone(), reqwest_client)
    };

    let capi_client = {
        let reqwest_client = reqwest_client(None, tls_config.as_ref())
            .expect("Failed to instantiate reqwest::Client.");
        ComputeApiClient::new(reqwest_client)
    };

    let vm_handler = VmHandler::new(&scl_client, &capi_client, "/var/lib/scl");

    // Main Loop to watch VM events and send heartbeat.
    loop {
        if let Err(e) = tokio::try_join!(
            vm_handler.run(config.controller_config.watch_event_timeout_ms),
            heartbeat(&scl_client, &ctrl)
        ) {
            log::error!("ERROR: MainLoop > {:?}", e);
            time::sleep(time::Duration::from_secs(1)).await;
        }
    }
}
