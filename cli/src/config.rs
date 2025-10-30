// SPDX-License-Identifier: GPL-2.0-only
use figment::{
    providers::{Env, Format, Serialized, Toml},
    Figment, Profile,
};
use scl_lib::tls_config::TlsConfigFiles;
use serde::{Deserialize, Serialize};

/// Configuration of sclctl.
#[derive(Debug, Deserialize, Serialize)]
pub struct Config {
    /// URL of the SCL API.
    pub api_url: String,

    #[serde(flatten)]
    pub tls: Option<TlsConfigFiles>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            api_url: "https://127.0.0.1:8008/api/v1".into(),
            tls: None,
        }
    }
}

/// Returns the sclctl run-time configuration. Considers `config/sclctl.toml`, environment
/// variables prefixed with `SCLCTL_` and falls back to [Default] values.
pub fn initialize_configuration() -> Config {
    Figment::new()
        .merge(Serialized::defaults(Config::default()))
        .merge(Toml::file("config/sclctl.toml").nested())
        .merge(Env::prefixed("SCLCTL_").global())
        .select(Profile::from_env_or("SCLCTL_PROFILE", "default"))
        .extract()
        .expect("Invalid config file")
}
