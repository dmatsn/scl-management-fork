// SPDX-License-Identifier: GPL-2.0-only
mod api;
mod dto;
mod hypervisors;
mod volumes;

use tracing::level_filters::LevelFilter;

use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = api::config::initialize_configuration();

    tracing_subscriber::registry()
        .with(LevelFilter::from(config.log_level))
        .with(tracing_subscriber::fmt::Layer::default())
        .init();

    let api_server = api::ComputeApiServer::from_config(&config);
    let router = api::v1::router(&config);

    api_server.start(router).await?;

    Ok(())
}
