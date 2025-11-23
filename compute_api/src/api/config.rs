// SPDX-License-Identifier: EUPL-1.2
use crate::hypervisors::CloudHypervisorConfig;

use figment::{
    providers::{Env, Serialized},
    Figment,
};

use serde::{Deserialize, Serialize};

use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;

use tracing::level_filters::LevelFilter;

/// Represents all possible logging level variants.
#[derive(Copy, Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum LogLevel {
    Off,
    Error,
    Warn,
    #[default]
    Info,
    Debug,
    Trace,
}

impl From<LogLevel> for LevelFilter {
    fn from(log_level: LogLevel) -> Self {
        match log_level {
            LogLevel::Off => LevelFilter::OFF,
            LogLevel::Error => LevelFilter::ERROR,
            LogLevel::Warn => LevelFilter::WARN,
            LogLevel::Info => LevelFilter::INFO,
            LogLevel::Debug => LevelFilter::DEBUG,
            LogLevel::Trace => LevelFilter::TRACE,
        }
    }
}

/// Contains all configuration options of the ComputeApiServer together.
#[derive(Debug, Deserialize, Serialize)]
pub struct Config {
    /// Listening IP address.
    pub address: IpAddr,
    /// Listening port number.
    pub port: u16,
    /// Logging level.
    pub log_level: LogLevel,
    /// CloudHypervisor configuration.
    pub cloud_hypervisor: CloudHypervisorConfig,
    /// Where everything related to volumes gets stored.
    pub volume_data_dir: PathBuf,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            address: IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0)),
            port: 4242,
            log_level: LogLevel::default(),
            cloud_hypervisor: CloudHypervisorConfig::default(),
            volume_data_dir: PathBuf::from("/var/lib/compute-api/volumes"),
        }
    }
}

/// Returns the run-time configuration. Considers environment variables
/// prefixed with `COMPUTE_API_` and falls back to [Default] values.
pub fn initialize_configuration() -> Config {
    Figment::new()
        .merge(Serialized::defaults(Config::default()))
        .merge(Env::prefixed("COMPUTE_API_").split("__"))
        .extract()
        .expect("Failed to parse configuration")
}
