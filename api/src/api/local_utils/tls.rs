// SPDX-License-Identifier: EUPL-1.2
use std::{fs::read, path::PathBuf, sync::Arc};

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

    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, CertificateRevocationListDer, PrivateKeyDer};
    use rustls::server::{ServerConfig, WebPkiClientVerifier};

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
        let cert = read_cert(PathBuf::from(cert))?;
        let key = read_key(PathBuf::from(key))?;
        let config_builder = ServerConfig::builder();

        let config = if is_mutual {
            // Add CA cert to root store.
            let mut root_cert_store = rustls::RootCertStore::empty();
            for ca_cert in read_cert(PathBuf::from(ca_cert))? {
                root_cert_store
                    .add(ca_cert)
                    .map_err(|e| format!("Invalid CA cert: {e}"))?;
            }

            // Add CRLs.
            let crls: Vec<CertificateRevocationListDer> = if let Some(path) = crl_path {
                let data = read_or_err(path)?;

                CertificateRevocationListDer::pem_slice_iter(&data)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|_| format!("Failed to parse CRL file '{}'", path.display()))?
            } else {
                vec![]
            };

            let client_verifier = WebPkiClientVerifier::builder(Arc::new(root_cert_store))
                .with_crls(crls)
                .build()
                .map_err(|_| "Failed to parse CRL")?;

            config_builder.with_client_cert_verifier(client_verifier)
        } else {
            config_builder.with_no_client_auth()
        }
        .with_single_cert(cert, key)
        .map_err(|e| format!("Failed to build TLS config: {}", e))?;

        Ok(config)
    }

    fn read_cert<'a>(path: PathBuf) -> Result<Vec<CertificateDer<'a>>, TlsConfigError> {
        let data = read_or_err(&path)?;
        CertificateDer::pem_slice_iter(&data)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| format!("Failed to parse certificate '{}'", path.display()))
    }

    fn read_key<'a>(path: PathBuf) -> Result<PrivateKeyDer<'a>, TlsConfigError> {
        let data = read_or_err(&path)?;
        PrivateKeyDer::from_pem_slice(&data)
            .map_err(|_| format!("Failed to parse key '{}'", path.display()))
    }
}

// Wrapper with mapped error around `[std::fs::read]`.
fn read_or_err(path: &PathBuf) -> Result<Vec<u8>, TlsConfigError> {
    let data = read(path).map_err(|_| format!("Failed to read '{}'", path.display()))?;
    Ok(data)
}
