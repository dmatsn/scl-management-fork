// SPDX-License-Identifier: EUPL-1.2
use crate::config::Config;
use crate::db::{Database, EtcdConnection};
use axum::Router;
use axum_server::tls_rustls::RustlsConfig;
use std::time::Duration;
use std::{net::SocketAddr, sync::Arc};
use tokio::sync::watch;
use tower_http::trace::TraceLayer;
use tracing::{error, info};

use self::api_extractor::get_router;

pub mod api_extractor;
pub mod local_utils;
pub mod v1;

pub type ExtractionError = figment::Error;

#[derive(Debug)]
pub enum ApiBuilderError {
    /// Represents errors that can occur while extracting config data from external files.
    SclApiConfig(ExtractionError),

    /// Represents errors that can occur while configuring the etcd database.
    Database(String),

    /// Represents errors that can occur while starting the axum server
    ServerExecution(String),
}

impl From<ExtractionError> for ApiBuilderError {
    fn from(e: figment::Error) -> Self {
        Self::SclApiConfig(e)
    }
}

pub struct SclApiServer {
    pub shutdown_hook_sender: watch::Sender<()>,
    pub shutdown_hook: watch::Receiver<()>,
    config: Config,
}

pub struct ServerState {
    pub db: Database,
    shutdown_hook: watch::Receiver<()>,
}

impl ServerState {
    #[cfg(any(test, feature = "openapi"))]
    pub fn default_with(db: Database) -> Self {
        Self {
            db,
            shutdown_hook: watch::channel(()).1,
        }
    }
}

impl SclApiServer {
    pub fn new(config: Config) -> Self {
        let (shutdown_hook_sender, shutdown_hook) = watch::channel(());

        Self {
            shutdown_hook_sender,
            shutdown_hook,
            config,
        }
    }

    /// Attaches the configured etcd database pool.
    async fn attach_db(&mut self) -> Result<Database, ApiBuilderError> {
        use local_utils::tls::*;

        let connect_options = match self.config.db_tls.as_ref() {
            Some(tls_config) => {
                let conn_options = database::build_mtls_etcd_options(&TlsConfig {
                    ca_cert: tls_config.ca_cert.clone(),
                    cert: tls_config.db_mtls.cert.clone(),
                    key: tls_config.db_mtls.key.clone(),
                    crl_path: None,
                })
                .map_err(ApiBuilderError::Database)?;
                Some(conn_options)
            }
            None => None,
        };

        let pool = EtcdConnection {
            endpoints: vec![self.config.db_url.clone()],
            options: connect_options,
        }
        .into_pool(10)
        .map_err(|e| ApiBuilderError::Database(e.to_string()))?;

        pool.get()
            .await
            .map(|_| Database {
                inner: Box::new(pool),
            })
            .map_err(|e| ApiBuilderError::Database(e.to_string()))
    }

    /// Returns a router with all API routes mounted.
    fn build_router(&self, db: Database) -> Router {
        get_router(Arc::new(ServerState {
            db,
            shutdown_hook: self.shutdown_hook.clone(),
        }))
        .layer(TraceLayer::new_for_http())
    }

    pub async fn start(mut self, with_disabled_tls: bool) -> Result<(), ApiBuilderError> {
        use local_utils::tls::*;

        let shutdown_handle = axum_server::Handle::new();
        let router = {
            let db = self.attach_db().await?;
            self.build_router(db)
        };

        tokio::spawn(shutdown_handler(
            shutdown_handle.clone(),
            self.shutdown_hook_sender,
        ));

        let server_url = format!("{}:{}", self.config.address, self.config.port)
            .parse::<SocketAddr>()
            .map_err(|e| ApiBuilderError::ServerExecution(e.to_string()))?;

        let protocol = if with_disabled_tls { "http" } else { "https" };
        info!("Server is running on {protocol}://{server_url}.");

        if with_disabled_tls {
            axum_server::bind(server_url)
                .handle(shutdown_handle)
                .serve(router.into_make_service())
                .await
                .map_err(|e| ApiBuilderError::ServerExecution(e.to_string()))?;
        } else {
            let tls_config = self.config.tls.ok_or(ApiBuilderError::ServerExecution(
                "No TLS configuration".into(),
            ))?;

            let server_config = server::build_tls_server_config(
                &TlsConfig {
                    ca_cert: tls_config.mutual.ca_certs,
                    cert: tls_config.certs,
                    key: tls_config.key,
                    crl_path: tls_config.crl_path,
                },
                tls_config.mutual.mandatory,
            )
            .map_err(ApiBuilderError::ServerExecution)?;

            let rustls_config = RustlsConfig::from_config(Arc::new(server_config));
            axum_server::bind_rustls(server_url, rustls_config)
                .handle(shutdown_handle)
                .serve(router.into_make_service())
                .await
                .map_err(|e| ApiBuilderError::ServerExecution(e.to_string()))?;
        }

        Ok(())
    }
}

async fn shutdown_handler(
    handle: axum_server::Handle<SocketAddr>,
    shutdown_hook_sender: watch::Sender<()>,
) -> Result<(), watch::error::SendError<()>> {
    match tokio::signal::ctrl_c().await {
        Ok(()) => {}
        Err(err) => {
            error!("Unable to listen for shutdown signal: {}", err);
        }
    }

    info!("Server is shutting down.");
    shutdown_hook_sender.send(())?;

    handle.graceful_shutdown(Some(Duration::from_secs(5)));

    Ok(())
}
