// SPDX-License-Identifier: GPL-2.0-only
use figment::{
    providers::{Env, Format, Serialized, Toml},
    Figment, Profile,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tracing::level_filters::LevelFilter;

#[derive(Debug, Deserialize, Serialize)]
pub struct Config {
    // API server IP address
    pub address: String,
    // API server port
    pub port: u16,
    /// Log filter level
    pub log_level: LogLevel,
    /// ETCD url
    pub db_url: String,
    /// PEM-encoded server mTLS certificate, key and revocation list
    pub tls: Option<TlsConfig4Scl>,
    /// DB PEM-encoded mTLS certificate and key
    #[serde(flatten)]
    pub db_tls: Option<TlsConfig4Db>,
}

#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum LogLevel {
    OFF,
    ERROR,
    WARN,
    INFO,
    DEBUG,
    TRACE,
}

impl From<LogLevel> for LevelFilter {
    fn from(log_level: LogLevel) -> Self {
        match log_level {
            LogLevel::OFF => LevelFilter::OFF,
            LogLevel::ERROR => LevelFilter::ERROR,
            LogLevel::WARN => LevelFilter::WARN,
            LogLevel::INFO => LevelFilter::INFO,
            LogLevel::DEBUG => LevelFilter::DEBUG,
            LogLevel::TRACE => LevelFilter::TRACE,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct TlsConfig4Scl {
    pub certs: String,
    pub key: String,
    pub crl_path: Option<PathBuf>,
    pub mutual: MtlsConfig4Scl,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct MtlsConfig4Scl {
    pub ca_certs: String,
    pub mandatory: bool,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct TlsConfig4Db {
    pub ca_cert: String,
    pub db_mtls: MtlsConfig4Db,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct MtlsConfig4Db {
    pub cert: String,
    pub key: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            address: "127.0.0.1".into(),
            port: 8008,
            log_level: LogLevel::INFO,
            db_url: "127.0.0.1:2379".into(),
            tls: None,
            db_tls: None,
        }
    }
}

/// Returns the run-time configuration. Considers `config/api.toml`,
/// environment variables prefixed with `SCL_API_` and falls back to
/// [Default] values.
pub fn initialize_configuration() -> Config {
    Figment::new()
        .merge(Serialized::defaults(Config::default()))
        .merge(Toml::file("config/api.toml").nested())
        .merge(Env::prefixed("SCL_API_").global())
        .select(Profile::from_env_or("SCL_API_PROFILE", "default"))
        .extract()
        .expect("Invalid config file")
}
