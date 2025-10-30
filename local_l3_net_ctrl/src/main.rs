// SPDX-License-Identifier: GPL-2.0-only
mod config;
mod error;
mod event_handler;

use error::L3CtrlError;
use log::error;

use node_lib::manager_utils::linux_networking::{ip_link, ip_netns};
use node_lib::manager_utils::{run_command, CmdRunner};

use scl_lib::api_objects::{Controller, ControllerKind, SclName};
use scl_lib::client::error::ClientError;
use scl_lib::client::{reqwest_client, SclClient};
use scl_lib::controller_utils::{heartbeat, ControllerBasicError, SclObjectController};
use scl_lib::LogError;

use simple_logger::SimpleLogger;

use std::fs;
use std::path::Path;

use tokio::time;

use crate::config::{initialize_configuration, Config};
use crate::event_handler::{setup_scl_bridge_if_required, RouterHandler};

#[tokio::main]
async fn main() -> Result<(), ClientError> {
    let config: Config = initialize_configuration();
    SimpleLogger::new()
        .with_level(config.log_level)
        .init()
        .expect("Failed to initialize logger, abort!");

    let tls_config = config
        .tls
        .as_ref()
        .map(|c| c.read_files().expect("Failed to read TLS configuration."));

    if initialize_environment(run_command, &config)
        .log_err()
        .is_err()
    {
        error!("Failed to initialize environment, abort!");
        std::process::exit(1);
    }

    let client = {
        let reqwest_client = reqwest_client(None, tls_config.as_ref())
            .map_err(|e| ClientError::Custom(e.to_string()))?;
        SclClient::new(config.api_url.clone(), reqwest_client)
    };
    let ctrl = Controller::new(
        SclName::try_from(config.name.clone()).unwrap(),
        ControllerKind::NetworkController,
    );

    loop {
        let router_handler = RouterHandler::new(&client, &config);

        if let Err(e) = tokio::try_join!(
            router_handler.run(config.watch_event_timeout_ms),
            heartbeat(&client, &ctrl),
        ) {
            error!("ERROR: MainLoop > {:?}", e);
            if let ControllerBasicError::Configuration(_) = e {
                error!("Aborting because of configuration error, fix environment ASAP!");
                std::process::exit(1);
            }

            time::sleep(time::Duration::from_secs(1)).await;
        }
    }
}

/// Checks if the environment is suitable for running the controller. If necessary,
/// the functions performs the following changes:
/// - create and enable the SCL bridge inside the gateway network namespace, assign IP address
/// - enable IPv4 forwarding in the kernel.
///
/// Returns an error if:
/// - the gateway network namespace does not exist,
/// - the gateway device inside the aforementioned namespace does not exist,
/// - any command interacting with the system fails.
fn initialize_environment(run_cmd: CmdRunner, config: &Config) -> Result<(), L3CtrlError> {
    if let Some(netns) = config.gateway_netns_name.as_deref() {
        if !ip_netns::netns_exists(run_cmd, netns)? {
            let msg = format!(
                "External gateway network namespace {} does not exist!",
                netns
            );
            return Err(ControllerBasicError::Configuration(msg).into());
        }
    }

    if !ip_link::device_exists(
        run_cmd,
        &config.gateway_name,
        config.gateway_netns_name.as_deref(),
    )? {
        let msg = format!(
            "External gateway device {} does not exist!",
            &config.gateway_name
        );
        return Err(ControllerBasicError::Configuration(msg).into());
    }

    setup_scl_bridge_if_required(
        run_cmd,
        config.gateway_netns_name.as_deref(),
        &config.scl_bridge_name,
        &config.scl_bridge_ip,
        &config.scl_bridge_netmask,
    )?;

    if !ip_forwarding_enabled()? {
        enable_ip_forwarding()?;
    }

    Ok(())
}

fn ip_forwarding_enabled() -> Result<bool, ControllerBasicError> {
    let path = Path::new("/proc/sys/net/ipv4/ip_forward");
    let content = fs::read_to_string(path).map_err(|e| {
        let msg = format!("Failed to read /proc/sys/net/ipv4/ip_forward: {}", e);
        ControllerBasicError::Configuration(msg)
    })?;
    Ok(content == "1\n")
}

fn enable_ip_forwarding() -> Result<(), ControllerBasicError> {
    let path = Path::new("/proc/sys/net/ipv4/ip_forward");
    fs::write(path, "1\n").map_err(|e| {
        let msg = format!("Failed to set /proc/sys/net/ipv4/ip_forward: {}", e);
        ControllerBasicError::Configuration(msg)
    })
}
