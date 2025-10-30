// SPDX-License-Identifier: GPL-2.0-only
use figment::{
    providers::{Env, Format, Serialized, Toml},
    Figment, Profile,
};

use log::LevelFilter;

use scl_lib::tls_config::TlsConfigFiles;

use serde::{Deserialize, Serialize};

use std::net::Ipv4Addr;

/// Run-time configuration of the L3 network controller for signle-node setups.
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

    /// Optional name of the gateway network namespace. If the value is None, the system's
    /// "default" namespace will be used.
    pub gateway_netns_name: Option<String>,

    /// Name of the gateway network interface, e.g. a physical NIC.
    pub gateway_name: String,

    /// Name of the bridge in the gateway network namespace that all "Routers" will be attached to.
    /// The controller will create the bridge if it does not exist. Defaults to `scl-br`.
    pub scl_bridge_name: String,

    /// IPv4 address of the SCL bridge. Defaults to `192.168.168.1`.
    pub scl_bridge_ip: Ipv4Addr,

    /// IPv4 netmask of the SCL bridge. Defaults to `255.255.255.0`.
    pub scl_bridge_netmask: Ipv4Addr,

    #[serde(flatten)]
    pub tls: Option<TlsConfigFiles>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: "scl-local-l3-net-ctrl".into(),
            api_url: "https://127.0.0.1:8008/api/v1".into(),
            log_level: LevelFilter::Warn,
            watch_event_timeout_ms: 10000,
            gateway_netns_name: None,
            gateway_name: "changeme".into(),
            scl_bridge_name: "scl-br".into(),
            scl_bridge_ip: Ipv4Addr::from([192, 168, 168, 1]),
            scl_bridge_netmask: Ipv4Addr::from([255, 255, 255, 0]),
            tls: None,
        }
    }
}

/// Returns the run-time configuration. Considers `config/sns_l3_network_controller.toml`,
/// environment variables prefixed with `SCL_SNS_L3_NETWORK_CONTROLLER_` and falls back to
/// [Default] values.
pub fn initialize_configuration() -> Config {
    Figment::new()
        .merge(Serialized::defaults(Config::default()))
        .merge(Toml::file("config/local_l3_net_ctrl.toml").nested())
        .merge(Env::prefixed("SCL_LOCAL_L3_NET_CTRL_").global())
        .select(Profile::from_env_or(
            "SCL_LOCAL_L3_NET_CTRL_PROFILE",
            "default",
        ))
        .extract()
        .expect("Invalid config file")
}
