// SPDX-License-Identifier: GPL-2.0-only
pub mod ip_address;
pub mod ip_link;
pub mod ip_netns;
pub mod ip_route;
pub mod iptables;

use std::net::Ipv4Addr;
use std::process::Command;

use scl_lib::api_objects::{SeparationContext, VlanTag};

use crate::manager_utils::{CmdRunner, NodeManagerError};

/// Prefix of all Linux network namespaces managed by the L2 network controller.
pub const NETWORK_NS_PREFIX: &str = "net-";

/// Prefix of all Linux bridge devices managed by the L2 network controller.
pub const BRIDGE_DEV_PREFIX: &str = "br-";

/// Path to the `ip` tool of the `iproute2` package.
pub const IP_PATH: &str = "ip";

/// Path to the `iptables` program.
pub const IPTABLES_PATH: &str = "iptables";

/// Derives the network namespace name form the `vlan_tag` of the [SeparationContext].
pub fn derive_net_ns_name(sc: &SeparationContext) -> String {
    format!("{}{}", NETWORK_NS_PREFIX, sc.vlan_tag)
}

/// Derives the bridge name form the `vlan_tag` of the [SeparationContext].
pub fn derive_bridge_name(sc: &SeparationContext) -> String {
    format!("{}{}", BRIDGE_DEV_PREFIX, sc.vlan_tag)
}

/// Derives the network namespace name from the [VlanTag].
pub fn derive_net_ns_name_from(vlan_tag: &VlanTag) -> String {
    format!("{}{}", NETWORK_NS_PREFIX, vlan_tag)
}

/// Derives the network namespace name from the [VlanTag].
pub fn derive_bridge_name_from(vlan_tag: &VlanTag) -> String {
    format!("{}{}", BRIDGE_DEV_PREFIX, vlan_tag)
}

/// Returns a `ip` command, which can be extended with subcommands.
///
/// If `netns` is `Some`, the command will be executed inside the
/// network namespace. Otherwise, the command will be executed in
/// the default network namespace.
///
/// The function is not suitable to be used with the subcommand
/// `exce`, as it requires a different structure.
///
/// # Example
///
/// ```
/// use node_lib::manager_utils::linux_networking::new_ip_command;
///
/// let mut cmd = new_ip_command(Some("abc"));
/// cmd.args(vec!["address", "show"]);
/// let cmd = format!("{:?}", &cmd).replace('\"', "");
/// assert_eq!(&cmd, "ip -netns abc address show")
/// ```
pub fn new_ip_command(netns: Option<&str>) -> Command {
    let mut cmd = Command::new(IP_PATH);
    if let Some(name) = netns {
        cmd.arg("-netns").arg(name);
    }
    cmd
}

#[cfg(test)]
pub(crate) mod test {
    use scl_lib::api_objects::{MetaData, SclName, SeparationContext, VlanTag};

    use super::*;

    use crate::manager_utils::{run_command, NodeManagerError};

    pub fn new_sc_with_vlan_tag(vlan_tag: u16) -> SeparationContext {
        SeparationContext {
            vlan_tag: VlanTag::try_from(vlan_tag).unwrap(),
            metadata: MetaData::new(SclName::try_from("something-something").unwrap()),
        }
    }

    /// Asserts that the complete [Command] string matches the `expected` string.
    pub fn expect_cmd_string(cmd: &Command, expected: &str) {
        let cmd = format!("{:?}", &cmd).replace('\"', "");
        assert_eq!(&cmd, expected);
    }

    #[test]
    fn test_run_command() {
        let cmd = Command::new("sh");
        assert!(run_command(cmd).is_ok());

        let cmd = Command::new("/this/should/not/work.lol");
        assert!(matches!(
            run_command(cmd),
            Err(NodeManagerError::Configuration(_))
        ));
    }

    #[test]
    fn test_derive_net_ns_name() {
        let sc = new_sc_with_vlan_tag(999);
        assert_eq!(derive_net_ns_name(&sc), "net-999".to_string());
    }

    #[test]
    fn test_derive_bridge_name() {
        let sc = new_sc_with_vlan_tag(999);
        assert_eq!(derive_bridge_name(&sc), "br-999".to_string());
    }
}
