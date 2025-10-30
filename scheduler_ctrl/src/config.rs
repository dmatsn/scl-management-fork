// SPDX-License-Identifier: GPL-2.0-only
use figment::{
    providers::{Env, Format, Serialized, Toml},
    Figment, Profile,
};

use log::LevelFilter;

use scl_lib::tls_config::TlsConfigFiles;
use serde::{Deserialize, Serialize};

/// Run-time configuration of the scheduler controller.
#[derive(Debug, Deserialize, Serialize)]
pub struct Config {
    /// Name of the controller used for registration with the SCL API.
    pub name: String,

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
            name: "scheduler".into(),
            api_url: "https://127.0.0.1:8008/api/v1".into(),
            log_level: LevelFilter::Info,
            watch_event_timeout_ms: 10000,
            tls: None,
        }
    }
}

/// Returns the scheduler run-time configuration. Considers `config/scheduler_ctrl.toml`, environment
/// variables prefixed with `SCL_SCHEDULER_CTRL` and falls back to [Default] values.
pub fn initialize_configuration() -> Config {
    Figment::new()
        .merge(Serialized::defaults(Config::default()))
        .merge(Toml::file("config/scheduler_ctrl.toml").nested())
        .merge(Env::prefixed("SCL_SCHEDULER_CTRL_").global())
        .select(Profile::from_env_or(
            "SCL_SCHEDULER_CTRL_PROFILE",
            "default",
        ))
        .extract()
        .expect("Invalid config file")
}
