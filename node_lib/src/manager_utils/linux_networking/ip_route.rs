// SPDX-License-Identifier: GPL-2.0-only
use std::net::Ipv4Addr;

use crate::manager_utils::linux_networking::new_ip_command;
use crate::manager_utils::{CmdRunner, NodeManagerError};

pub fn add_default_route(
    run_cmd: CmdRunner,
    netns_name: &str,
    gw_ip: &Ipv4Addr,
    via_device: &str,
) -> Result<(), NodeManagerError> {
    let mut cmd = new_ip_command(Some(netns_name));
    cmd.args(["route", "add", "default", "via"])
        .arg(gw_ip.to_string())
        .arg("dev")
        .arg(via_device);

    run_cmd(cmd).map(|_| ())
}

pub fn has_default_route(
    run_cmd: CmdRunner,
    netns_name: &str,
    gw_ip: &Ipv4Addr,
    via_device: &str,
) -> Result<bool, NodeManagerError> {
    let mut cmd = new_ip_command(Some(netns_name));
    cmd.args(["route", "show", "default"]);

    let pattern = format!("default via {} dev {}", gw_ip, via_device);
    for line in run_cmd(cmd)?.lines() {
        if line.starts_with(&pattern) {
            return Ok(true);
        }
    }

    Ok(false)
}

#[cfg(test)]
pub(crate) mod test {
    use super::*;

    use crate::manager_utils::linux_networking::test::expect_cmd_string;
    use crate::manager_utils::linux_networking::IP_PATH;

    #[test]
    fn test_add_default_route_mock() {
        let runner = |cmd| {
            expect_cmd_string(
                &cmd,
                &format!(
                    "{} -netns net-123 route add default via 123.124.125.126 dev br-456",
                    IP_PATH
                ),
            );
            Ok(String::from(""))
        };
        assert!(add_default_route(
            runner,
            "net-123",
            &Ipv4Addr::new(123, 124, 125, 126),
            "br-456"
        )
        .is_ok());
    }

    #[test]
    fn test_has_default_route_mock() {
        let runner = |cmd| {
            expect_cmd_string(
                &cmd,
                &format!("{} -netns net-123 route show default", IP_PATH),
            );
            Ok(String::from("default via 123.124.125.126 dev br-456"))
        };
        assert!(has_default_route(
            runner,
            "net-123",
            &Ipv4Addr::new(123, 124, 125, 126),
            "br-456"
        )
        .is_ok());
    }
}
