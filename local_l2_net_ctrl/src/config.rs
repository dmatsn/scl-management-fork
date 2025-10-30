// SPDX-License-Identifier: GPL-2.0-only
use figment::{
    providers::{Env, Format, Serialized, Toml},
    Figment, Profile,
};

use log::LevelFilter;

use scl_lib::tls_config::TlsConfigFiles;

use serde::{Deserialize, Serialize};

/// Run-time configuration of the local L2 network controller.
#[derive(Debug, Deserialize, Serialize)]
pub struct Config {
    /// Name of the controller instance.
    pub name: String,

    /// SCL API root path.
    pub api_url: String,

    /// Log filter level.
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
            name: "scl-local-l2-net-ctrl".into(),
            api_url: "https://127.0.0.1:8008/api/v1".into(),
            log_level: LevelFilter::Warn,
            watch_event_timeout_ms: 10000,
            tls: None,
        }
    }
}

/// Returns the run-time configuration. Considers `config/local_l2_net_ctrl.toml`,
/// environment variables prefixed with `SCL_LOCAL_L2_NET_CTRL_` and falls back to
/// [Default] values.
pub fn initialize_configuration() -> Config {
    Figment::new()
        .merge(Serialized::defaults(Config::default()))
        .merge(Toml::file("config/local_l2_net_ctrl.toml").nested())
        .merge(Env::prefixed("SCL_LOCAL_L2_NET_CTRL_").global())
        .select(Profile::from_env_or(
            "SCL_LOCAL_L2_NET_CTRL_PROFILE",
            "default",
        ))
        .extract()
        .expect("Invalid config file")
}
