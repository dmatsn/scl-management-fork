// SPDX-License-Identifier: EUPL-1.2
#[cfg(feature = "server")]
pub mod config;
pub mod v1;

#[cfg(feature = "server")]
pub use server::ComputeApiServer;

#[cfg(feature = "server")]
mod server {
    #[cfg(feature = "openapi")]
    use crate::api::v1::service::AppState;
    #[cfg(feature = "openapi")]
    use aide::{openapi::OpenApi, transform::TransformOpenApi};
    use axum::serve;
    use node_lib::aide_helpers::router::RouterType;
    use std::net::SocketAddr;
    use tokio::net::TcpListener;
    use tracing::log::{error, info};

    use super::config;

    /// Represents a server instance and provides functions for creating and executing the
    /// HTTP server.
    pub struct ComputeApiServer {
        /// Listening [SocketAddr].
        address: SocketAddr,
    }

    impl ComputeApiServer {
        /// Constructs and returns a [ComputeApiServer] object from a [config::Config].
        pub fn from_config(config: &config::Config) -> Self {
            Self {
                address: SocketAddr::new(config.address, config.port),
            }
        }

        /// Captures SIGTERM signals, closes all open connections and terminates the server.
        async fn shutdown_handler() {
            if let Err(err) = tokio::signal::ctrl_c().await {
                error!("Unable to listen for shutdown signal: {}", err);
            }

            info!("Shutdown signal received, starting graceful shutdown");
        }

        #[cfg(not(feature = "openapi"))]
        /// Attaches the provided routes to the HTTP server and executes it.
        ///
        /// This function only returns in the case of an error or when the server is terminated.
        pub async fn start(self, router: RouterType<()>) -> Result<(), String> {
            info!("Start listening on '{}'.", self.address);
            let listener = TcpListener::bind(self.address)
                .await
                .map_err(|e| format!("Failed to bind to port: {}", e))?;

            serve(listener, router)
                .with_graceful_shutdown(Self::shutdown_handler())
                .await
                .map_err(|e| e.to_string())?;

            info!("Server is shutting down.");
            Ok(())
        }

        #[cfg(feature = "openapi")]
        pub async fn start(self, router: RouterType<()>) -> Result<(), String> {
            error!("Server cannot run with openapi flags.");
            Ok(())
        }

        #[cfg(feature = "openapi")]
        /// Derives the OpenAPI specification of the [`ComputeApiServer`] in JSON.
        pub fn derive_openapi() -> Result<String, String> {
            aide::generate::extract_schemas(true);
            let mut api = OpenApi::default();
            let app_state = AppState::from_config(&config::Config::default());
            let router = super::v1::service::router(app_state);
            let _ = router.finish_api_with(&mut api, transform_openapi);

            let json = serde_json::to_value(api).map_err(|e| e.to_string())?;
            serde_json::to_string_pretty(&json).map_err(|e| e.to_string())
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
}
