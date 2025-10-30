// SPDX-License-Identifier: GPL-2.0-only
use log::info;

use crate::manager_utils::linux_networking::{ip_link, new_ip_command, NETWORK_NS_PREFIX};
use crate::manager_utils::{CmdRunner, NodeManagerError};

/// Returns the network namespaces gathered from `ip netns`.
pub fn get_net_ns_names(run_cmd: CmdRunner) -> Result<Vec<String>, NodeManagerError> {
    let mut cmd = new_ip_command(None);
    cmd.args(vec!["netns", "list"]);
    run_cmd(cmd).map(|s| filter_net_ns_names_from_ip_netns_list_output(&s))
}

/// Filters the named network namespace names from `ip netns` stdout and provides them as `Vec<String>`.
pub fn filter_net_ns_names_from_ip_netns_list_output(output: &str) -> Vec<String> {
    output
        .lines()
        .filter(|l| l.starts_with(NETWORK_NS_PREFIX))
        // TODO ignore numbers like "net-4094 (id: 0)"
        .map(|s| {
            let splits: Vec<&str> = s.split(" (id: ").collect();
            splits[0].to_string()
        })
        .collect()
}

/// Creates a Linux network namespace with the specified name and enables the local interface.
pub fn create_network_namespace_and_enable_lo(
    run_cmd: CmdRunner,
    net_ns_name: &str,
) -> Result<(), NodeManagerError> {
    info!("Creating network namespace {}", net_ns_name);
    let mut cmd = new_ip_command(None);
    cmd.args(vec!["netns", "add"]).arg(net_ns_name);
    let _ = run_cmd(cmd)?;

    info!("Enabling lo in network namespace {}", net_ns_name);
    ip_link::enable_network_device(run_cmd, "lo", Some(net_ns_name))
}

/// Removes the Linux network namespace with the specified name.
pub fn remove_network_namespace(
    run_cmd: CmdRunner,
    net_ns_name: &str,
) -> Result<(), NodeManagerError> {
    info!("Remove network namespace {}", net_ns_name);
    let mut cmd = new_ip_command(None);
    cmd.args(vec!["netns", "delete"]).arg(net_ns_name);
    run_cmd(cmd).map(|_| ())
}

pub fn netns_exists(run_cmd: CmdRunner, netns: &str) -> Result<bool, NodeManagerError> {
    let mut cmd = new_ip_command(None);
    cmd.args(["netns", "list"]);

    for line in run_cmd(cmd)?.lines() {
        let splits: Vec<&str> = line.split(' ').collect();
        if matches!(splits.first(), Some(s) if s == &netns) {
            return Ok(true);
        }
    }

    Ok(false)
}

#[cfg(test)]
pub(crate) mod test {
    use super::*;

    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::manager_utils::linux_networking::test::expect_cmd_string;
    use crate::manager_utils::linux_networking::IP_PATH;

    #[test]
    fn test_filter_net_ns_names_from_ip_netns_list_output() {
        let mut expected = vec![
            "net-4064", "net-4063", "net-1111", "net-111", "net-11", "net-1", "net-foo", "banana",
            "apple",
        ];

        let mut result = filter_net_ns_names_from_ip_netns_list_output(&expected.join("\n"));
        result.sort();

        let _ = expected.pop(); // Remove "apple".
        let _ = expected.pop(); // Remove "banana".
        expected.sort_unstable();

        let expected = expected
            .into_iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        assert_eq!(result, expected);
    }

    #[test]
    fn test_get_net_ns_names() {
        let runner = |cmd| {
            expect_cmd_string(&cmd, &format!("{} netns list", IP_PATH));
            Ok(String::from("net-333\nnet-4094 (id: 0)\n"))
        };
        let r = get_net_ns_names(runner).unwrap();
        assert_eq!(r, vec!["net-333".to_string(), "net-4094".to_string()]);
    }

    static TEST_CREATE_NETWORK_NAMESPACE_COUNTER: AtomicUsize = AtomicUsize::new(0);
    #[test]
    fn test_create_network_namespace_mock() {
        let runner = |cmd| {
            let old_value = TEST_CREATE_NETWORK_NAMESPACE_COUNTER.fetch_add(1, Ordering::SeqCst);
            if old_value == 0 {
                expect_cmd_string(&cmd, &format!("{} netns add foo", IP_PATH));
            } else {
                expect_cmd_string(&cmd, &format!("{} -netns foo link set lo up", IP_PATH));
            }
            Ok(String::from(""))
        };
        assert!(create_network_namespace_and_enable_lo(runner, "foo").is_ok());
    }

    #[test]
    fn test_remove_network_namespace_mock() {
        let runner = |cmd| {
            expect_cmd_string(&cmd, &format!("{} netns delete bar", IP_PATH));
            Ok(String::from(""))
        };
        assert!(remove_network_namespace(runner, "bar").is_ok());
    }

    #[test]
    fn test_netns_exists() {
        let runner = |cmd| {
            expect_cmd_string(&cmd, &format!("{} netns list", IP_PATH));
            Ok(String::from("routing (id: 0)\nsc-test\n\n"))
        };

        assert!(netns_exists(runner, "sc-test").unwrap());
        assert!(!netns_exists(runner, "foobar").unwrap());
    }
}
