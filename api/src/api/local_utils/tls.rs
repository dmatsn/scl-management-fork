// SPDX-License-Identifier: GPL-2.0-only
use std::{fs::read, path::PathBuf, sync::Arc};

use rustls_pemfile::Item;

pub struct TlsConfig {
    pub ca_cert: String,
    pub cert: String,
    pub key: String,
    pub crl_path: Option<PathBuf>,
}

type TlsConfigError = String;

pub mod database {
    use etcd_client::ConnectOptions;

    use super::*;

    /// Returns Etcd client configuration parameters required to configure
    /// TLS with mutual authentication.
    pub fn build_mtls_etcd_options(
        TlsConfig {
            ca_cert, cert, key, ..
        }: &TlsConfig,
    ) -> Result<ConnectOptions, TlsConfigError> {
        // Read files.
        let ca = read_or_err(&ca_cert.into())?;
        let db_cert = read_or_err(&cert.into())?;
        let db_key = read_or_err(&key.into())?;

        // Build database options with enabled mTLS.
        let mut etcd_tls_options =
            etcd_client::TlsOptions::new().ca_certificate(etcd_client::Certificate::from_pem(ca));
        etcd_tls_options =
            etcd_tls_options.identity(etcd_client::Identity::from_pem(db_cert, db_key));

        Ok(ConnectOptions::new().with_tls(etcd_tls_options))
    }
}

pub mod server {
    use super::*;

    use rustls::server::{ServerConfig, UnparsedCertRevocationList};

    /// Returns the server configuration required to secure
    /// the endpoints of the SCL API with (m)TLS.
    pub fn build_tls_server_config(
        TlsConfig {
            ca_cert,
            cert,
            key,
            crl_path,
        }: &TlsConfig,
        is_mutual: bool,
    ) -> Result<ServerConfig, TlsConfigError> {
        // Read files.
        let ca = read_or_err(&ca_cert.into())?;
        let server_cert = read_or_err(&cert.into())?;
        let server_key = read_or_err(&key.into())?;

        // Parse contents.
        let ca = match rustls_pemfile::read_one(&mut ca.as_ref())
            .map_err(|_| "Unable to read CA file.".to_string())?
        {
            Some(Item::X509Certificate(ca)) => ca,
            _ => return Err("Invalid CA cert".into()),
        };
        let server_cert = rustls_pemfile::certs(&mut server_cert.as_ref())
            .map_err(|_| "Unable to read server cert.".to_string())?
            .into_iter()
            .map(rustls::Certificate)
            .collect();
        let server_key = match rustls_pemfile::read_one(&mut server_key.as_ref())
            .map_err(|_| "Unable to read server key.".to_string())?
        {
            Some(Item::RSAKey(key)) | Some(Item::PKCS8Key(key)) => rustls::PrivateKey(key),
            _ => return Err("Failed to parse server key".into()),
        };

        let crls = match crl_path {
            Some(path) => {
                let crl_bytes = read_or_err(&path.into())?;
                rustls_pemfile::crls(&mut crl_bytes.as_ref())
                    .map_err(|_| "Unable to read certificate revocation list.".to_string())?
                    .into_iter()
                    .map(UnparsedCertRevocationList)
                    .collect()
            }
            None => vec![],
        };

        // Build server config with enabled (m)TLS.
        let config_builder = ServerConfig::builder().with_safe_defaults();

        let config = match is_mutual {
            true => {
                let mut root_cert_store = rustls::RootCertStore::empty();
                root_cert_store
                    .add(&rustls::Certificate(ca))
                    .map_err(|e| format!("Invalid CA cert: {e}"))?;
                config_builder.with_client_cert_verifier(Arc::new(
                    rustls::server::AllowAnyAuthenticatedClient::new(root_cert_store)
                        .with_crls(crls)
                        .map_err(|_| "Failed to parse CRL")?,
                ))
            }
            _ => config_builder.with_no_client_auth(),
        }
        .with_single_cert(server_cert, server_key)
        .map_err(|_| "Bad TLS certs")?;

        Ok(config)
    }
}

// Wrapper with mapped error around `[std::fs::read]`.
fn read_or_err(path: &PathBuf) -> Result<Vec<u8>, TlsConfigError> {
    let data = read(path).map_err(|_| format!("Failed to read '{}'", path.display()))?;
    Ok(data)
}
