// SPDX-License-Identifier: EUPL-1.2
#[cfg(feature = "openapi")]
use aide::openapi::OpenApi;
#[cfg(feature = "openapi")]
use aide::transform::TransformOpenApi;
use axum::serve;
use log::{error, info};
use node_lib::aide_helpers::router::RouterType;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tower_http::trace::TraceLayer;

use crate::config::Config;

mod response;
mod v1;

/// A general error type for any errors the axum server might encounter.
#[derive(Debug)]
pub enum ApiServerError {
    /// Represents errors that can occur while starting the axum server.
    Execution(String),

    #[cfg(feature = "openapi")]
    OpenApiGeneration(String),
}

impl std::fmt::Display for ApiServerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use ApiServerError::*;
        match self {
            Execution(e) => write!(f, "Execution error: {}", e),
            #[cfg(feature = "openapi")]
            OpenApiGeneration(e) => write!(f, "OAS generation error: {}", e),
        }
    }
}

impl std::error::Error for ApiServerError {}

/// Run-time state that endpoint handlers can have access to.
#[derive(Clone)]
pub struct ServerState {
    /// Network interface that will be used as a VLAN gateway.
    /// Required for multi-node setups.
    vlan_gateway: Option<String>,
}

impl ServerState {
    /// Returns the configured VLAN interface.
    pub fn vlan_gateway(&self) -> Option<&str> {
        self.vlan_gateway.as_deref()
    }
}

/// The representation of the Node's L2 network manager API server, which
/// contains functions required to initialize, configure, and start the server.
pub struct NodeL2NetApiServer {
    /// API server IP address.
    address: String,

    /// API server port.
    port: u16,

    /// Axum endpoints and services.
    router: RouterType<()>,
}

impl NodeL2NetApiServer {
    pub fn new(config: Config) -> Self {
        Self {
            router: Self::prepare_router(&config),
            address: config.address,
            port: config.port,
        }
    }

    /// Builds the Router, attaches the app state and a tracing layer.
    fn prepare_router(config: &Config) -> RouterType<()> {
        let state = Arc::new(ServerState {
            vlan_gateway: config.vlan_gateway_interface_name.clone(),
        });

        // The type magic (treating Router<Arc<ServerState>> as Router<()>) is required to
        // satisfy trait bounds later-on and is recommended by the axum team, see
        // https://docs.rs/axum/latest/axum/routing/struct.Router.html#method.with_state.
        RouterType::<Arc<ServerState>>::new()
            .merge(v1::net_l2::routes())
            .layer(TraceLayer::new_for_http())
            .with_state(state)
    }

    /// Captures `SIGTERM` signals, closes all open connections and terminates the server.
    async fn shutdown_handler() {
        if let Err(err) = tokio::signal::ctrl_c().await {
            error!("Unable to listen for shutdown signal: {}", err);
        }

        info!("Shutdown signal received, starting graceful shutdown");
    }

    #[cfg(not(feature = "openapi"))]
    /// Starts the axum server.
    ///
    /// This function only returns in the case of an error or when the server is terminated.
    pub async fn start(self) -> Result<(), ApiServerError> {
        let server_url = format!("{}:{}", self.address, self.port)
            .parse::<SocketAddr>()
            .map_err(|e| ApiServerError::Execution(format!("Failed to parse address: {}", e)))?;
        let listener = TcpListener::bind(server_url)
            .await
            .map_err(|e| ApiServerError::Execution(format!("Failed to bind port: {}", e)))?;

        info!("Server is starting on http://{server_url}");
        serve(listener, self.router)
            .with_graceful_shutdown(Self::shutdown_handler())
            .await
            .map_err(|e| ApiServerError::Execution(e.to_string()))?;

        Ok(())
    }

    #[cfg(feature = "openapi")]
    pub async fn start(self) -> Result<(), ApiServerError> {
        Ok(())
    }

    #[cfg(feature = "openapi")]
    /// Derives the OpenAPI specification of the [`NodeL2NetApiServer`] in JSON.
    pub fn derive_openapi() -> Result<String, ApiServerError> {
        aide::generate::extract_schemas(true);
        let mut api = OpenApi::default();
        let config = Config::default();
        let server = NodeL2NetApiServer::new(config);
        let _ = server.router.finish_api_with(&mut api, transform_openapi);

        let json = serde_json::to_value(api)
            .map_err(|e| ApiServerError::OpenApiGeneration(e.to_string()))?;
        serde_json::to_string_pretty(&json)
            .map_err(|e| ApiServerError::OpenApiGeneration(e.to_string()))
    }
}

/// Modifies the title and the version of the generated OASs with values
/// obtained from `CARGO_PKG_NAME` and `CARGO_PKG_VERSION`.
#[cfg(feature = "openapi")]
fn transform_openapi(api: TransformOpenApi) -> TransformOpenApi {
    let title = option_env!("CARGO_PKG_NAME").expect("CARGO_PKG_NAME must be defined!");
    let api = api.title(title);
    let version = option_env!("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION must be defined!");
    api.version(version)
}
