// SPDX-License-Identifier: GPL-2.0-only
use log::LevelFilter;

use scl_lib::api_objects::SclName;
use scl_lib::tls_config::TlsConfigFiles;

use serde::{Deserialize, Serialize};

/// Run-time configuration of the VM controller.
#[derive(Debug, Deserialize, Serialize)]
pub struct Config {
    /// Name of the controller used for registration with the SCL API.
    pub name: String,
    /// The name of the node on which the hypervisor is running.
    pub node_name: SclName,
    /// URL to the root of the SCL API.
    pub api_url: String,
    /// Log level to configure the verbosity of the output.
    pub log_level: LevelFilter,
    /// Time period in milliseconds after which waiting for an `SclEvent` should be interrupted
    /// in order to perform a full synchronization.
    pub watch_event_timeout_ms: u64,
    #[serde(flatten)]
    pub tls: Option<TlsConfigFiles>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: "scl-vm-ctrl".into(),
            node_name: SclName::try_from("localhost").unwrap(),
            api_url: "https://127.0.0.1:8008/api/v1".into(),
            log_level: LevelFilter::Info,
            watch_event_timeout_ms: 10000,
            tls: None,
        }
    }
}
