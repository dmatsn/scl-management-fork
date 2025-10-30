// SPDX-License-Identifier: GPL-2.0-only
use log::{error, info};
use node_l2_net_api_lib::api;
use node_l2_net_api_lib::config::{initialize_configuration, Config};
use node_lib::manager_utils::run_command;
use scl_lib::LogError;
use std::process::exit;
use tracing_subscriber::{prelude::__tracing_subscriber_SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> Result<(), api::ApiServerError> {
    let config: Config = initialize_configuration();
    tracing_subscriber::registry()
        .with(config.get_tracing_level_filter())
        .with(tracing_subscriber::fmt::Layer::default())
        .init();

    if config.validate(run_command).log_err().is_err() {
        error!("Initialization check failed, abort!");
        exit(1);
    }

    let api_server = api::NodeL2NetApiServer::new(config);

    info!("Starting server...");
    api_server.start().await?;

    Ok(())
}
