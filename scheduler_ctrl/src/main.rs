// SPDX-License-Identifier: GPL-2.0-only
mod config;
mod event_handler;

use log::error;

use scl_lib::api_objects::{Controller, ControllerKind, SclName};
use scl_lib::client::error::ClientError;
use scl_lib::client::{reqwest_client, SclClient};
use scl_lib::controller_utils::{heartbeat, SclObjectController};

use simple_logger::SimpleLogger;

use tokio::time;

use crate::config::{initialize_configuration, Config};
use crate::event_handler::VmHandler;

#[tokio::main]
async fn main() -> Result<(), ClientError> {
    let config: Config = initialize_configuration();
    SimpleLogger::new()
        .with_level(config.log_level)
        .init()
        .unwrap();

    let tls_config = config
        .tls
        .map(|c| c.read_files().expect("Failed to read TLS configuration."));

    let client = {
        let reqwest_client = reqwest_client(None, tls_config.as_ref())
            .map_err(|e| ClientError::Custom(e.to_string()))?;
        SclClient::new(config.api_url.clone(), reqwest_client)
    };
    let ctrl = Controller::new(
        SclName::try_from(config.name).unwrap(),
        ControllerKind::SchedulerController,
    );

    // Main loop: run VM handler and send heartbeat.
    loop {
        let handler = VmHandler::new(&client);
        if let Err(e) = tokio::try_join!(
            handler.run(config.watch_event_timeout_ms),
            heartbeat(&client, &ctrl),
        ) {
            error!("ERROR: MainLoop > {:?}", e);
            time::sleep(time::Duration::from_millis(100)).await;
        }
    }
}
