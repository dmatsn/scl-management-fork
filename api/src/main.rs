// SPDX-License-Identifier: GPL-2.0-only
use tracing::level_filters::LevelFilter;
use tracing::{info, warn};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use scl_api_lib::api;
use scl_api_lib::config::initialize_configuration;

#[tokio::main]
async fn main() -> Result<(), Box<api::ApiBuilderError>> {
    let config = initialize_configuration();
    tracing_subscriber::registry()
        .with(LevelFilter::from(config.log_level))
        .with(tracing_subscriber::fmt::Layer::default())
        .init();

    let api_server = api::SclApiServer::new(config);

    info!("Starting server...");

    let disabled_tls = cfg!(feature = "disable-tls");
    if disabled_tls {
        warn!("TLS support should NEVER be disabled in production!")
    }

    api_server.start(disabled_tls).await?;

    Ok(())
}
