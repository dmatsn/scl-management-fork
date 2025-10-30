// SPDX-License-Identifier: GPL-2.0-only
mod config;
mod convenience_traits;
mod error;
mod event_handler;
mod volume_helpers;

use reqwest::Client;

use scl_lib::api_objects::{Controller, ControllerKind, SclName};
use scl_lib::client::error::ClientError;
use scl_lib::client::{reqwest_client, SclClient};
use scl_lib::controller_utils::{heartbeat, SclObjectController};

use std::convert::TryFrom;
use std::fs::create_dir_all;
use std::process::{Command, Stdio};

use simple_logger::SimpleLogger;

use tokio::time;

use crate::config::{initialize_configuration, Config};
use crate::event_handler::VolumeHandler;

#[tokio::main]
async fn main() -> Result<(), ClientError> {
    // Initialize configuration with defaults + read config file + read env.
    let config: Config = initialize_configuration();

    SimpleLogger::new()
        .with_level(config.log_level)
        .init()
        .unwrap();

    // Check if `qemu-img` is available as a binary.
    Command::new("qemu-img")
        .arg("--version")
        // Ignore standard output from this subprocess so our
        // logging to standard output is not interrupted.
        .stdout(Stdio::null())
        .status()
        .expect("can spawn 'qemu-img' command as a subprocess");

    create_dir_all(&config.volume_root_directory).expect("Failed to create volume root directory");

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
        ControllerKind::StorageController,
    );

    // Main loop: run Volume handler and send heartbeat.
    loop {
        let handler = VolumeHandler::new(
            config.volume_root_directory.to_owned(),
            &client,
            Client::new(),
        );

        if let Err(e) = tokio::try_join!(
            heartbeat(&client, &ctrl),
            handler.run(config.watch_event_timeout_ms)
        ) {
            println!("ERROR: MainLoop > {:?}", e);
            time::sleep(time::Duration::from_millis(100)).await;
        }
    }
}
