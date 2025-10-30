// SPDX-License-Identifier: GPL-2.0-only
use std::{
    fs::File,
    io::{self, Read},
    path::PathBuf,
};

use serde::{Deserialize, Serialize};

/// Define file paths to certificate files.
#[derive(Debug, Deserialize, Serialize)]
pub struct TlsConfigFiles {
    /// The CA file that contains the PEM-encoded TLS root certificates to authenticate the SCL API.
    pub ca_cert_file: PathBuf,
    /// PEM-encoded client certificate file.
    pub client_cert_file: PathBuf,
    /// PEM-encoded client key file.
    pub client_key_file: PathBuf,
    /// PEM-encoded certificate revocation list file.
    pub crl_file: Option<PathBuf>,
}

/// Key and certificate data for TLS authentication.
pub struct TlsConfig {
    pub ca_cert: Vec<u8>,
    pub client_cert: Vec<u8>,
    pub client_key: Vec<u8>,
    pub crl: Vec<u8>,
}

impl TlsConfigFiles {
    /// Read key and certificate data from configured files.
    pub fn read_files(&self) -> Result<TlsConfig, io::Error> {
        let mut ca_cert: Vec<u8> = Vec::new();
        File::open(&self.ca_cert_file)?.read_to_end(&mut ca_cert)?;

        let mut client_cert: Vec<u8> = Vec::new();
        File::open(&self.client_cert_file)?.read_to_end(&mut client_cert)?;

        let mut client_key: Vec<u8> = Vec::new();
        File::open(&self.client_key_file)?.read_to_end(&mut client_key)?;

        let crl = match &self.crl_file {
            Some(path) => {
                let mut crl = Vec::new();
                File::open(path)?.read_to_end(&mut crl)?;
                crl
            }
            None => vec![],
        };
        Ok(TlsConfig {
            ca_cert,
            client_cert,
            client_key,
            crl,
        })
    }
}
