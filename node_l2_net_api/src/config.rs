// SPDX-License-Identifier: GPL-2.0-only
use figment::{
    providers::{Env, Format, Serialized, Toml},
    Figment,
};
use log::LevelFilter;
use node_lib::manager_utils::linux_networking::ip_link;
use node_lib::manager_utils::{CmdRunner, NodeManagerError};
use scl_lib::api_objects::VlanTag;
use serde::{Deserialize, Serialize};

use crate::derive_vlan_subinterface_name;

/// The initial configuration of the API server.
#[derive(Debug, Deserialize, Serialize)]
pub struct Config {
    /// API server IP address.
    pub address: String,

    /// API server port.
    pub port: u16,

    /// Log filter level.
    pub log_level: LevelFilter,

    /// Existing gateway interface in the default network namespace that
    /// will be used to connect the same VLANs across multiple machines.
    ///
    /// Use a value of `None` for single-node setups.
    pub vlan_gateway_interface_name: Option<String>,
}

impl Config {
    /// Returns [tracing_subscriber::filter::LevelFilter] constant that corresponds to
    /// the current logging level set on the server. The return value can be used to
    /// to customize a desired logging layer for [`tracing_subscriber`], which is currently
    /// the logging library used.
    pub fn get_tracing_level_filter(&self) -> tracing_subscriber::filter::LevelFilter {
        match self.log_level {
            log::LevelFilter::Off => tracing_subscriber::filter::LevelFilter::OFF,
            log::LevelFilter::Error => tracing_subscriber::filter::LevelFilter::ERROR,
            log::LevelFilter::Warn => tracing_subscriber::filter::LevelFilter::WARN,
            log::LevelFilter::Info => tracing_subscriber::filter::LevelFilter::INFO,
            log::LevelFilter::Debug => tracing_subscriber::filter::LevelFilter::DEBUG,
            log::LevelFilter::Trace => tracing_subscriber::filter::LevelFilter::TRACE,
        }
    }

    /// Fails when the config will cause any obvious problems.
    ///
    /// Returns an error if:
    /// - `vlan_gateway_interface_name` does not exist,
    /// - `vlan_gateway_interface_name` is too long.
    pub fn validate(&self, run: CmdRunner) -> Result<(), NodeManagerError> {
        if let Some(vlan_gateway) = self.vlan_gateway_interface_name.as_deref() {
            if !ip_link::device_exists(run, vlan_gateway, None)? {
                let msg = format!("VLAN gateway interface \"{vlan_gateway}\" does not exist!");
                return Err(NodeManagerError::Configuration(msg));
            }

            // Check whether we can derive valid VLAN subinterface names with example value.
            let vlan_tag = VlanTag::try_from(4000).unwrap(); // Safe, tested via unit test.
            derive_vlan_subinterface_name(vlan_gateway, &vlan_tag)
                .map(|_| ())
                .map_err(|_| {
                    let msg =
                        "VLAN gateway interface name is too long, subinterface creation will fail!";
                    NodeManagerError::Configuration(msg.to_string())
                })
        } else {
            Ok(())
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            address: "127.0.0.1".into(),
            port: 9000,
            log_level: LevelFilter::Info,
            vlan_gateway_interface_name: None,
        }
    }
}

/// Returns the run-time configuration. Considers `config/node_l2_net_api.toml`,
/// environment variables prefixed with `NODE_L2_NET_API_` and falls back to
/// [Default] values.
pub fn initialize_configuration() -> Config {
    Figment::new()
        .merge(Serialized::defaults(Config::default()))
        .merge(Toml::file("config/node_l2_net_api.toml").nested())
        .merge(Env::prefixed("NODE_L2_NET_API_").global())
        .extract()
        .expect("Invalid config file")
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn test_config_check() {
        // Prepare CmdRunners that mock system interaction results.
        let ok_runner = |_| Ok(String::from(""));
        let err_runner = |_| Err(NodeManagerError::Configuration("".into()));

        let mut config = Config {
            vlan_gateway_interface_name: Some("1234567890".into()), // Name length is OK.
            ..Config::default()
        };

        assert!(config.validate(ok_runner).is_ok());
        assert!(config.validate(err_runner).is_err());

        config.vlan_gateway_interface_name = Some("12345678901".into()); // Name is too long.
        assert!(config.validate(ok_runner).is_err());
    }
}
