// SPDX-License-Identifier: GPL-2.0-only
use log::info;
use scl_lib::api_objects::VlanTag;

use crate::manager_utils::linux_networking::{new_ip_command, BRIDGE_DEV_PREFIX};
use crate::manager_utils::{CmdRunner, NodeManagerError};

/// Returns the bridge names gathered from `ip -netns <net_ns_name> link show type bridge`.
pub fn get_bridge_names(
    run_cmd: CmdRunner,
    net_ns_name: &str,
) -> Result<Vec<String>, NodeManagerError> {
    let mut cmd = new_ip_command(Some(net_ns_name));
    cmd.args(["link", "show", "type", "bridge"]);
    run_cmd(cmd).map(|s| filter_device_names_from_ip_link_show_output(&s))
}

/// Creates Linux bridge device within an existing network namespace.
pub fn create_bridge(
    run_cmd: CmdRunner,
    bridge_name: &str,
    net_ns_name: Option<&str>,
) -> Result<(), NodeManagerError> {
    info!("Create bridge {:?}/{}", &net_ns_name, bridge_name);
    let mut cmd = new_ip_command(net_ns_name);
    cmd.arg("link")
        .arg("add")
        .arg(bridge_name)
        .arg("type")
        .arg("bridge");
    run_cmd(cmd).map(|_| ())
}

pub fn enable_network_device(
    run_cmd: CmdRunner,
    device_name: &str,
    net_ns_name: Option<&str>,
) -> Result<(), NodeManagerError> {
    let mut cmd = new_ip_command(net_ns_name);
    cmd.arg("link").arg("set").arg(device_name).arg("up");
    run_cmd(cmd).map(|_| ())
}

/// Returns the tap device names gathered from `ip -netns <net_ns_name> tuntap list`.
pub fn get_tap_names(
    run_cmd: CmdRunner,
    net_ns_name: &str,
) -> Result<Vec<String>, NodeManagerError> {
    let mut cmd = new_ip_command(Some(net_ns_name));
    cmd.args(vec!["tuntap", "list"]);
    run_cmd(cmd).map(|s| filter_tap_device_names_from_tuntap_list_output(&s))
}

pub fn filter_tap_device_names_from_tuntap_list_output(output: &str) -> Vec<String> {
    let mut names = vec![];
    for line in output.lines() {
        let splits: Vec<&str> = line.split(": ").collect();
        if splits.len() >= 2 && splits[1].starts_with("tap") {
            names.push(splits[0].to_string())
        }
    }
    names
}

/// Returns the master device name derived from `ip -netns <net_ns_name> show <tap_name>`.
pub fn get_master_device(
    run_cmd: CmdRunner,
    net_ns_name: &str,
    tap_name: &str,
) -> Result<Option<String>, NodeManagerError> {
    let mut cmd = new_ip_command(Some(net_ns_name));
    cmd.arg("link").arg("show").arg(tap_name);
    run_cmd(cmd).map(|s| filter_master_device_from_ip_link_output(&s))
}

pub fn filter_master_device_from_ip_link_output(output: &str) -> Option<String> {
    if let Some(first_line) = output.lines().next() {
        let splits = first_line.split(' ').collect::<Vec<_>>();
        let mut iterator = splits.iter();
        while let Some(&item) = iterator.next() {
            if item == "master" {
                return iterator.next().map(|s| s.to_string());
            }
        }
    }
    None
}

pub fn create_tap_device(
    run_cmd: CmdRunner,
    net_ns_name: &str,
    tap_name: &str,
) -> Result<(), NodeManagerError> {
    info!("Create tap {}/{}", net_ns_name, tap_name);
    let mut cmd = new_ip_command(Some(net_ns_name));
    cmd.arg("tuntap")
        .arg("add")
        .arg(tap_name)
        .arg("mode")
        .arg("tap");
    run_cmd(cmd).map(|_| ())
}

pub fn delete_tap_device(
    run_cmd: CmdRunner,
    net_ns_name: &str,
    tap_name: &str,
) -> Result<(), NodeManagerError> {
    info!("Delete tap {}/{}", net_ns_name, tap_name);
    let mut cmd = new_ip_command(Some(net_ns_name));
    cmd.arg("tuntap")
        .arg("delete")
        .arg(tap_name)
        .arg("mode")
        .arg("tap");
    run_cmd(cmd).map(|_| ())
}

/// This function is idempotent regarding resulting state and return values.
pub fn link_device_with_bridge(
    run_cmd: CmdRunner,
    net_ns_name: Option<&str>,
    bridge_name: &str,
    device_name: &str,
) -> Result<(), NodeManagerError> {
    info!(
        "Link tap {:?}/{} with {:?}/{}",
        &net_ns_name, device_name, &net_ns_name, bridge_name
    );
    let mut cmd = new_ip_command(net_ns_name);
    cmd.args(["link", "set"])
        .arg(device_name)
        .arg("master")
        .arg(bridge_name);
    run_cmd(cmd).map(|_| ())
}

pub fn create_veth_pair(
    run_cmd: CmdRunner,
    veth_a_name: &str,
    netns_a_name: &str,
    veth_b_name: &str,
    netns_b_name: Option<&str>,
) -> Result<(), NodeManagerError> {
    let mut cmd = new_ip_command(None);
    cmd.args(["link", "add"])
        .arg(veth_a_name)
        .arg("netns")
        .arg(netns_a_name)
        .args(["type", "veth", "peer", "name"])
        .arg(veth_b_name);

    if let Some(netns) = netns_b_name {
        cmd.arg("netns").arg(netns);
    }

    run_cmd(cmd).map(|_| ())
}

pub fn device_exists(
    run_cmd: CmdRunner,
    device: &str,
    netns: Option<&str>,
) -> Result<bool, NodeManagerError> {
    let mut cmd = new_ip_command(netns);
    cmd.args(["link", "show"]).arg(device);

    let msg = format!("Device \"{}\" does not exist.\n", device);
    match run_cmd(cmd) {
        Ok(_) => Ok(true),
        Err(NodeManagerError::System(s)) if s.contains(&msg) => Ok(false),
        Err(e) => Err(e),
    }
}

pub fn delete_device(
    run_cmd: CmdRunner,
    device_name: &str,
    netns: Option<&str>,
) -> Result<(), NodeManagerError> {
    let mut cmd = new_ip_command(netns);
    cmd.args(["link", "delete"]).arg(device_name);
    run_cmd(cmd).map(|_| ())
}

/// Filters the device names from `ip link` stdout and provides them as `Vec<String>`.
pub fn filter_device_names_from_ip_link_show_output(output: &str) -> Vec<String> {
    let mut names = vec![];
    for line in output.lines() {
        let splits: Vec<&str> = line.split(": ").collect();
        if splits.len() >= 3
            && splits[0].parse::<u64>().is_ok()
            && splits[1].starts_with(BRIDGE_DEV_PREFIX)
        // TODO filter state UP | state UNKNOWN?
        {
            names.push(splits[1].to_string())
        }
    }
    names
}

/// Creates an 802.1Q network subinterface with the name specified via `new_interface`
/// in the default network namespace from an existing gateway interface and an
/// unassigned VLAN tag.
///
/// The created interface needs to be enabled.
pub fn create_vlan_subinterface(
    run_cmd: CmdRunner,
    gateway: &str,
    vlan_tag: &VlanTag,
    new_interface: &str,
) -> Result<(), NodeManagerError> {
    let mut cmd = new_ip_command(None);
    cmd.args(["link", "add", "link"])
        .arg(gateway)
        .arg("name")
        .arg(new_interface)
        .args(["type", "vlan", "id"])
        .arg(vlan_tag.to_string());
    run_cmd(cmd).map(|_| ())
}

/// Moves a network interface from the default network namespace into the
/// specified network namespace.
pub fn move_interface_to_netns(
    run_cmd: CmdRunner,
    interface: &str,
    netns: &str,
) -> Result<(), NodeManagerError> {
    let mut cmd = new_ip_command(None);
    cmd.args(["link", "set"])
        .arg(interface)
        .arg("netns")
        .arg(netns);
    run_cmd(cmd).map(|_| ())
}

#[cfg(test)]
pub(crate) mod test {
    use super::*;

    use crate::manager_utils::linux_networking::test::expect_cmd_string;
    use crate::manager_utils::linux_networking::IP_PATH;

    #[test]
    fn test_filter_device_names_from_ip_link_show_output() {
        let input = [
            "1: lo: <LOOPBACK> mtu 65536 qdisc noop state DOWN mode DEFAULT group default qlen 1000",
            "    link/loopback 00:00:00:00:00:00 brd 00:00:00:00:00:00",
            "2: br-4063: <BROADCAST,MULTICAST> mtu 1500 qdisc noop state DOWN mode DEFAULT group default qlen 1000",
            "    link/ether a6:4f:bb:7c:ef:b7 brd ff:ff:ff:ff:ff:ff",
            "3: br-4062: <BROADCAST,MULTICAST> mtu 1500 qdisc noop state UNKNOWN mode DEFAULT group default qlen 1000",
            "    link/ether a6:4f:bb:7c:ef:b7 brd ff:ff:ff:ff:ff:ff",
            "333: br-4061: <BROADCAST,MULTICAST> mtu 1500 qdisc noop state UP mode DEFAULT group default qlen 1000",
            "    link/ether e2:e3:c8:1c:f2:6a brd ff:ff:ff:ff:ff:ff",
            "433: yolo: <BROADCAST,MULTICAST> mtu 1500 qdisc noop state DOWN mode DEFAULT group default qlen 1000",
            "    link/ether be:85:ed:af:f9:ad brd ff:ff:ff:ff:ff:ff",
            "9001: fun: <BROADCAST,MULTICAST> mtu 1500 qdisc noop state DOWN mode DEFAULT group default qlen 1000",
            "    link/ether 86:d4:bb:25:98:9f brd ff:ff:ff:ff:ff:ff"
        ];

        let result = filter_device_names_from_ip_link_show_output(&input.join("\n"));
        let expected = vec![
            "br-4063".to_string(),
            "br-4062".to_string(),
            "br-4061".to_string(),
        ];
        assert_eq!(result, expected);
    }

    #[test]
    fn test_get_bridge_names() {
        let runner = |cmd| {
            expect_cmd_string(
                &cmd,
                &format!("{} -netns net-333 link show type bridge", IP_PATH),
            );
            let br = "2: br-333: <BROADCAST,MULTICAST>\n20: br-4011: <BROADCAST,MULTICAST>";
            Ok(br.to_string())
        };
        let r = get_bridge_names(runner, "net-333").unwrap();
        assert_eq!(r, vec!["br-333".to_string(), "br-4011".to_string()]);
    }

    #[test]
    fn test_create_bridge_mock() {
        let runner = |cmd| {
            expect_cmd_string(
                &cmd,
                &format!("{} -netns net-123 link add br-456 type bridge", IP_PATH),
            );
            Ok(String::from(""))
        };
        assert!(create_bridge(runner, "br-456", Some("net-123")).is_ok());
    }

    #[test]
    fn test_get_tap_device() {
        let runner = |cmd| {
            expect_cmd_string(&cmd, &format!("{} -netns net01 tuntap list", IP_PATH));
            Ok(String::from(""))
        };
        assert!(get_tap_names(runner, "net01").is_ok());
    }

    #[test]
    fn test_filter_tap_device_names_from_tuntap_list_output() {
        let input = [
            "mytap: tap persist",
            "tiptoptap: tap persist",
            "otherstuff: fun",
        ];

        let result = filter_tap_device_names_from_tuntap_list_output(&input.join("\n"));
        assert_eq!(vec!["mytap".to_string(), "tiptoptap".to_string()], result);
    }

    #[test]
    fn test_get_master_device() {
        let runner = |cmd| {
            expect_cmd_string(&cmd, &format!("{} -netns net01 link show tabby", IP_PATH));
            Ok(String::from(""))
        };
        assert!(get_master_device(runner, "net01", "tabby").is_ok());
    }

    #[test]
    fn test_filter_master_device_from_ip_link_output() {
        let inputs = vec![
            "6: mytap: <NO-CARRIER,BROADCAST,MULTICAST,UP> mtu 1500 qdisc fq_codel master foo state DOWN mode DEFAULT group default qlen 1000",
            "7: othertap: <BROADCAST,MULTICAST> mtu 1500 qdisc noop state DOWN mode DEFAULT group default qlen 1000"
        ];

        let outputs = inputs
            .into_iter()
            .map(filter_master_device_from_ip_link_output)
            .collect::<Vec<_>>();
        assert_eq!(outputs, vec![Some(String::from("foo")), None]);
    }

    #[test]
    fn test_create_tap_mock() {
        let runner = |cmd| {
            expect_cmd_string(
                &cmd,
                &format!("{} -netns net01 tuntap add tap01 mode tap", IP_PATH),
            );
            Ok(String::from(""))
        };
        assert!(create_tap_device(runner, "net01", "tap01").is_ok());
    }

    #[test]
    fn test_delete_tap_mock() {
        let runner = |cmd| {
            expect_cmd_string(
                &cmd,
                &format!("{} -netns net01 tuntap delete tap01 mode tap", IP_PATH),
            );
            Ok(String::from(""))
        };
        assert!(delete_tap_device(runner, "net01", "tap01").is_ok());
    }

    #[test]
    fn test_link_tap_with_bridge() {
        let runner = |cmd| {
            expect_cmd_string(
                &cmd,
                &format!("{} -netns net01 link set tap01 master br01", IP_PATH),
            );
            Ok(String::from(""))
        };
        assert!(link_device_with_bridge(runner, Some("net01"), "br01", "tap01").is_ok());
    }

    #[test]
    fn test_create_veth_pair() {
        let runner = |cmd| {
            expect_cmd_string(
                &cmd,
                &format!(
                    "{} link add veth1 netns net1 type veth peer name veth2 netns net2",
                    IP_PATH
                ),
            );
            Ok(String::from(""))
        };
        assert!(create_veth_pair(runner, "veth1", "net1", "veth2", Some("net2")).is_ok());
    }

    #[test]
    fn test_enable_device() {
        let runner = |cmd| {
            expect_cmd_string(&cmd, &format!("{} -netns bar link set foo up", IP_PATH));
            Ok(String::from(""))
        };

        assert!(enable_network_device(runner, "foo", Some("bar")).is_ok());
    }

    #[test]
    fn test_device_exists() {
        let runner = |cmd| {
            expect_cmd_string(&cmd, &format!("{} -netns bar link show foo", IP_PATH));
            Err(NodeManagerError::System(String::from(
                "Device \"foo\" does not exist.\n",
            )))
        };

        assert!(device_exists(runner, "foo", Some("bar")).is_ok());
    }

    #[test]
    fn test_delete_device() {
        let runner = |cmd| {
            expect_cmd_string(&cmd, &format!("{} -netns bar link delete foo", IP_PATH));
            Ok(String::from(""))
        };

        assert!(delete_device(runner, "foo", Some("bar")).is_ok());
    }

    #[test]
    fn test_create_vlan_interface() {
        let runner = |cmd| {
            let expected = "link add link foo name foo.42 type vlan id 42";
            expect_cmd_string(&cmd, &format!("{} {}", IP_PATH, expected));
            Ok(String::from(""))
        };

        assert!(
            create_vlan_subinterface(runner, "foo", &VlanTag::try_from(42).unwrap(), "foo.42")
                .is_ok()
        );
    }

    #[test]
    fn test_move_device_to_netns() {
        let runner = |cmd| {
            expect_cmd_string(&cmd, &format!("{} link set foo netns bar", IP_PATH));
            Ok(String::from(""))
        };

        assert!(move_interface_to_netns(runner, "foo", "bar").is_ok());
    }
}
