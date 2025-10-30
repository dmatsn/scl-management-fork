// SPDX-License-Identifier: GPL-2.0-only
use log::info;

use std::net::Ipv4Addr;

use crate::manager_utils::linux_networking::{ip_link, new_ip_command};
use crate::manager_utils::{CmdRunner, NodeManagerError};

/// Assigns the IP address and netmask to the device.
pub fn assign_ip_addr_to_device(
    run_cmd: CmdRunner,
    net_ns_name: Option<&str>,
    device_name: &str,
    ip_addr: &Ipv4Addr,
    ip_netmask: &Ipv4Addr,
) -> Result<(), NodeManagerError> {
    let addr = format!("{}/{}", ip_addr, ip_netmask);
    info!(
        "Assign address {} to device {:?}/{}",
        &addr, net_ns_name, device_name
    );
    let mut cmd = new_ip_command(net_ns_name);
    cmd.arg("address")
        .arg("add")
        .arg(&addr)
        .arg("dev")
        .arg(device_name);
    run_cmd(cmd).map(|_| ())
}

/// Checks whether a network device has an IPv4 address. Also returns `Ok(false)` if the
/// devices does not exist.
pub fn device_has_ipv4_address(
    run_cmd: CmdRunner,
    device: &str,
    netns: Option<&str>,
) -> Result<bool, NodeManagerError> {
    if !ip_link::device_exists(run_cmd, device, netns)? {
        Ok(false)
    } else {
        let mut cmd = new_ip_command(netns);
        cmd.args(["address", "show"]).arg(device);
        let stdout = run_cmd(cmd)?;
        Ok(stdout.contains("inet ")) // Trailing space is significant - ipv6 ips are listed as "inet6".
    }
}

#[cfg(test)]
pub(crate) mod test {
    use super::*;

    use crate::manager_utils::linux_networking::test::expect_cmd_string;
    use crate::manager_utils::linux_networking::IP_PATH;

    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn test_assign_ip_to_device_mock() {
        let runner = |cmd| {
            expect_cmd_string(
                &cmd,
                &format!(
                    "{} -netns net01 address add 192.168.10.1/255.255.255.0 dev br01",
                    IP_PATH,
                ),
            );
            Ok(String::from(""))
        };
        let ip_addr = Ipv4Addr::new(192, 168, 10, 1);
        let netmask = Ipv4Addr::new(255, 255, 255, 0);
        assert!(
            assign_ip_addr_to_device(runner, Some("net01"), "br01", &ip_addr, &netmask).is_ok()
        );
    }

    static TEST_DEVICE_HAS_IPV4_ADDRESS_COUNTER: AtomicUsize = AtomicUsize::new(0);
    #[test]
    fn test_device_has_ipv4_address_mock() {
        let runner = |cmd| {
            let old_value = TEST_DEVICE_HAS_IPV4_ADDRESS_COUNTER.fetch_add(1, Ordering::SeqCst);
            if old_value == 0 {
                expect_cmd_string(&cmd, &format!("{} -netns net01 link show scl-br", IP_PATH,));
                Ok(String::from(""))
            } else {
                let output = [
                    "5: scl-br: <BROADCAST,MULTICAST,UP,LOWER_UP> mtu 1500 qdisc noqueue state UP group default qlen 1000",
                    "    link/ether ce:ad:5f:c2:d4:52 brd ff:ff:ff:ff:ff:ff",
                    "    inet 192.168.10.1/24 scope global scl-br",
                    "       valid_lft forever preferred_lft forever",
                    "    inet 192.168.77.1/24 scope global scl-br",
                    "       valid_lft forever preferred_lft forever",
                    "    inet6 fe80::244d:1fff:fee3:4dae/64 scope link ",
                    "       valid_lft forever preferred_lft forever"
                ];
                expect_cmd_string(
                    &cmd,
                    &format!("{} -netns net01 address show scl-br", IP_PATH,),
                );
                Ok(output.join("\n"))
            }
        };
        assert!(device_has_ipv4_address(runner, "scl-br", Some("net01")).unwrap());
    }
}
