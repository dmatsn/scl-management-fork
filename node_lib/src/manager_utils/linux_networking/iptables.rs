// SPDX-License-Identifier: GPL-2.0-only
use std::fmt::{Display, Formatter};

use crate::manager_utils::linux_networking::{
    CmdRunner, Command, Ipv4Addr, NodeManagerError, IPTABLES_PATH, IP_PATH,
};

/// Layer 4 protocol selector.
#[derive(Debug)]
pub enum TcpOrUdp {
    Tcp,
    Udp,
}

impl Display for TcpOrUdp {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Tcp => write!(f, "tcp"),
            Self::Udp => write!(f, "udp"),
        }
    }
}

/// Returns a new `iptables` command that is optionally scoped in network
/// namespace specified via `netns`.
///
/// Note: The command will fail if the specified `netns` does not exist,
/// so make sure to take that into consideration.
fn new_iptables_command(netns: Option<&str>) -> Command {
    if let Some(netns) = netns {
        let mut cmd = Command::new(IP_PATH);
        cmd.args(["netns", "exec"]).arg(netns).arg(IPTABLES_PATH);
        cmd
    } else {
        Command::new(IPTABLES_PATH)
    }
}

/// Enables network address translation with
/// `iptables -t nat -A POSTROUTING -o <out_dev> -j MASQUERADE`
///
/// Fails if the specified `netns` does not exist.
pub fn enable_nat(
    run_cmd: CmdRunner,
    netns: Option<&str>,
    out_dev: &str,
) -> Result<(), NodeManagerError> {
    let mut cmd = new_iptables_command(netns);
    cmd.args(["-t", "nat", "-A", "POSTROUTING", "-o"])
        .arg(out_dev)
        .args(["-j", "MASQUERADE"]);

    run_cmd(cmd).map(|_| ())
}

/// Permits traffic forwarding from the `in_dev` to the `out_dev` network interface.
/// If enabled, `restrict` permits the flow only for `RELATED` and `ESTABLISHED`
/// connections.
///
/// Fails if the specified `netns` does not exist.
pub fn allow_traffic_forwarding(
    run_cmd: CmdRunner,
    netns: Option<&str>,
    in_dev: &str,
    out_dev: &str,
    restrict: bool,
) -> Result<(), NodeManagerError> {
    let mut cmd = new_iptables_command(netns);
    cmd.args(["-A", "FORWARD", "-i"])
        .arg(in_dev)
        .arg("-o")
        .arg(out_dev);

    if restrict {
        cmd.args(["-m", "state", "--state", "RELATED,ESTABLISHED"]);
    }
    cmd.args(["-j", "ACCEPT"]);

    run_cmd(cmd).map(|_| ())
}

/// Configures port forwarding where the destination of TCP or UDP packets
/// addressed to `<in_ip>:<in_port>` will be rewritten to `<fwd_to_ip>:<fwd_to_port>`
/// and forwarded.
///
/// Fails if the specified `netns` does not exist.
///
/// Calling this function will execute the following commands:
///
/// ```sh no_run
/// iptables -t nat -A PREROUTING \
///   -d <in_ip> -p <protocol> --dport <in_port> \
///   -j DNAT --to <fwd_to_ip>:<fwd_to_port>
///
/// # If there is a default REJECT POLICY, this entry adds an exception to the whitelist.
/// iptables -A FORWARD -d <fwd_to_ip> -p <protocol> --dport <fwd_to_port> -j ACCEPT
/// ```
pub fn add_port_forwarding_rule(
    run_cmd: CmdRunner,
    protocol: TcpOrUdp,
    in_ip: &Ipv4Addr,
    in_port: u16,
    fwd_to_ip: &Ipv4Addr,
    fwd_to_port: u16,
    netns: Option<&str>,
) -> Result<(), NodeManagerError> {
    let mut cmd = new_iptables_command(netns);
    cmd.args(["-t", "nat", "-A", "PREROUTING", "-d"])
        .arg(in_ip.to_string())
        .arg("-p")
        .arg(&protocol.to_string())
        .arg("--dport")
        .arg(in_port.to_string())
        .args(["-j", "DNAT", "--to"])
        .arg(format!("{}:{}", fwd_to_ip, fwd_to_port));
    let _ = run_cmd(cmd)?;

    let mut cmd = new_iptables_command(netns);
    cmd.args(["-A", "FORWARD", "-d"])
        .arg(fwd_to_ip.to_string())
        .arg("-p")
        .arg(&protocol.to_string())
        .arg("--dport")
        .arg(fwd_to_port.to_string())
        .args(["-j", "ACCEPT"]);

    run_cmd(cmd).map(|_| ())
}

/// Removes the configuration created by [`add_port_forwarding_rule`].
///
/// Fails if the specified `netns` does not exist.
pub fn remove_port_forwarding_rule(
    run_cmd: CmdRunner,
    protocol: TcpOrUdp,
    in_ip: &Ipv4Addr,
    in_port: u16,
    fwd_to_ip: &Ipv4Addr,
    fwd_to_port: u16,
    netns: Option<&str>,
) -> Result<(), NodeManagerError> {
    let mut cmd = new_iptables_command(netns);
    cmd.args(["-t", "nat", "-D", "PREROUTING", "-d"])
        .arg(in_ip.to_string())
        .arg("-p")
        .arg(&protocol.to_string())
        .arg("--dport")
        .arg(in_port.to_string())
        .args(["-j", "DNAT", "--to"])
        .arg(format!("{}:{}", fwd_to_ip, fwd_to_port));
    let _ = run_cmd(cmd)?;

    let mut cmd = new_iptables_command(netns);
    cmd.args(["-D", "FORWARD", "-d"])
        .arg(fwd_to_ip.to_string())
        .arg("-p")
        .arg(&protocol.to_string())
        .arg("--dport")
        .arg(fwd_to_port.to_string())
        .args(["-j", "ACCEPT"]);

    run_cmd(cmd).map(|_| ())
}

/// Flushes the `filter` tables with `iptables -t nat -F`.
///
/// Fails if the specified `netns` does not exist.
pub fn flush_filter_table(run_cmd: CmdRunner, netns: Option<&str>) -> Result<(), NodeManagerError> {
    let mut cmd = new_iptables_command(netns);
    cmd.args(["-t", "filter", "-F"]);
    run_cmd(cmd).map(|_| ())
}

/// Flushes the `nat` tables with `iptables -t nat -F`.
///
/// Fails if the specified `netns` does not exist.
pub fn flush_nat_table(run_cmd: CmdRunner, netns: Option<&str>) -> Result<(), NodeManagerError> {
    let mut cmd = new_iptables_command(netns);
    cmd.args(["-t", "nat", "-F"]);
    run_cmd(cmd).map(|_| ())
}

#[cfg(test)]
pub(crate) mod test {
    use super::*;
    use crate::manager_utils::linux_networking::test::expect_cmd_string;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn test_enable_nat() {
        let runner = |cmd| {
            expect_cmd_string(
                &cmd,
                &format!(
                    "{} netns exec net1 {} -t nat -A POSTROUTING -o foo -j MASQUERADE",
                    IP_PATH, IPTABLES_PATH
                ),
            );
            Ok(String::from(""))
        };
        assert!(enable_nat(runner, Some("net1"), "foo").is_ok());
    }

    static TEST_ADD_FORWARD_PORT_RULE: AtomicUsize = AtomicUsize::new(0);
    #[test]
    fn test_add_port_forwarding_rule() {
        let runner = |cmd| {
            let old_value = TEST_ADD_FORWARD_PORT_RULE.fetch_add(1, Ordering::SeqCst);
            let expected_nat_cmd = |tcp_or_udp| {
                format!(
                "{} netns exec net {} -t nat -A PREROUTING -d 111.111.111.111 -p {} --dport 2222 -j DNAT --to 222.222.222.222:4444",
                IP_PATH,
                IPTABLES_PATH,
                tcp_or_udp
            )
            };
            let expected_filter_cmd = |tcp_or_udp| {
                format!(
                "{} netns exec net {} -A FORWARD -d 222.222.222.222 -p {} --dport 4444 -j ACCEPT",
                IP_PATH, IPTABLES_PATH, tcp_or_udp
            )
            };
            if old_value == 0 {
                expect_cmd_string(&cmd, &expected_nat_cmd("tcp"));
            } else if old_value == 1 {
                expect_cmd_string(&cmd, &expected_filter_cmd("tcp"));
            } else if old_value == 2 {
                expect_cmd_string(&cmd, &expected_nat_cmd("udp"));
            } else {
                expect_cmd_string(&cmd, &expected_filter_cmd("udp"));
            }
            Ok(String::from(""))
        };

        assert!(add_port_forwarding_rule(
            runner,
            TcpOrUdp::Tcp,
            &Ipv4Addr::new(111, 111, 111, 111),
            2222,
            &Ipv4Addr::new(222, 222, 222, 222),
            4444,
            Some("net")
        )
        .is_ok());

        assert!(add_port_forwarding_rule(
            runner,
            TcpOrUdp::Udp,
            &Ipv4Addr::new(111, 111, 111, 111),
            2222,
            &Ipv4Addr::new(222, 222, 222, 222),
            4444,
            Some("net")
        )
        .is_ok());
    }

    static TEST_REMOVE_FORWARD_PORT_RULE: AtomicUsize = AtomicUsize::new(0);
    #[test]
    fn test_remove_port_forwarding_rule() {
        let runner = |cmd| {
            let old_value = TEST_REMOVE_FORWARD_PORT_RULE.fetch_add(1, Ordering::SeqCst);
            let expected_nat_cmd = |tcp_or_udp| {
                format!(
                    "{} netns exec net {} -t nat -D PREROUTING -d 111.111.111.111 -p {} --dport 2222 -j DNAT --to 222.222.222.222:4444",
                    IP_PATH,
                    IPTABLES_PATH,
                    tcp_or_udp
                )
            };
            let expected_filter_cmd = |tcp_or_udp| {
                format!(
                    "{} netns exec net {} -D FORWARD -d 222.222.222.222 -p {} --dport 4444 -j ACCEPT",
                    IP_PATH,
                    IPTABLES_PATH,
                    tcp_or_udp
                )
            };
            if old_value == 0 {
                expect_cmd_string(&cmd, &expected_nat_cmd("tcp"));
            } else if old_value == 1 {
                expect_cmd_string(&cmd, &expected_filter_cmd("tcp"));
            } else if old_value == 2 {
                expect_cmd_string(&cmd, &expected_nat_cmd("udp"));
            } else {
                expect_cmd_string(&cmd, &expected_filter_cmd("udp"));
            }
            Ok(String::from(""))
        };

        assert!(remove_port_forwarding_rule(
            runner,
            TcpOrUdp::Tcp,
            &Ipv4Addr::new(111, 111, 111, 111),
            2222,
            &Ipv4Addr::new(222, 222, 222, 222),
            4444,
            Some("net")
        )
        .is_ok());

        assert!(remove_port_forwarding_rule(
            runner,
            TcpOrUdp::Udp,
            &Ipv4Addr::new(111, 111, 111, 111),
            2222,
            &Ipv4Addr::new(222, 222, 222, 222),
            4444,
            Some("net")
        )
        .is_ok());
    }

    #[test]
    fn test_flush_nat_table() {
        let runner = |cmd| {
            expect_cmd_string(
                &cmd,
                &format!("{} netns exec net123 {} -t nat -F", IP_PATH, IPTABLES_PATH),
            );
            Ok(String::from(""))
        };
        assert!(flush_nat_table(runner, Some("net123")).is_ok());
    }

    #[test]
    fn test_flush_filter_table() {
        let runner = |cmd| {
            expect_cmd_string(
                &cmd,
                &format!(
                    "{} netns exec net321 {} -t filter -F",
                    IP_PATH, IPTABLES_PATH
                ),
            );
            Ok(String::from(""))
        };
        assert!(flush_filter_table(runner, Some("net321")).is_ok());
    }

    #[test]
    fn test_allow_traffic_forwarding() {
        let runner = |cmd| {
            expect_cmd_string(
                &cmd,
                &format!(
                    "{IP_PATH} netns exec net777 {IPTABLES_PATH} -A FORWARD -i \
                    foo -o bar -m state --state RELATED,ESTABLISHED -j ACCEPT",
                ),
            );
            Ok(String::from(""))
        };

        assert!(allow_traffic_forwarding(runner, Some("net777"), "foo", "bar", true).is_ok());
    }
}
