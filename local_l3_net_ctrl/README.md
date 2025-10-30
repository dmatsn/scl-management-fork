# Single node setup L3 network controller

## About

This crate provides the `scl-local-l3-net-ctrl`. The controller
manages L3 network infrastructure tied to SC specific *Routers*.

The current implementation allows routing of IPv4 traffic via source
NATing and destination NATing. Thus, a properly configured Router enables
VMs to reach the internet via a configured gateway device, and optionally
makes ports of VMs inside the SC available to the gateway network.

The controller operates in the following network topology:

![L3 Network Topologie](../docs/img/l3-network-topology.drawio.svg)

A Router consists of:
- an *external IP* that will be assigned by the controller to a veth device connected to the *SCL bridge*,
- an *internal IP* that will be assigned by the controller to the *SC specific bridge* and that should
  be used as gateway address within SC VMs,
- optional port forwarding rules that map ports of the *external IP* to user
  specified TCP addresses (for instance, some SSH port of some SC VMs) inside the
  SC specific network namespace. Support for UDP port forwarding will be added in the future.

### Behavior

The core logic of the controller is depicted below:

![L3 Network Controller Behavior](../docs/img/sns-l3-network-controller-behavior.drawio.svg)

#### Controller is responsible to resolve name conflicts in shared contexts

The veth devices must be created in shared namespaces: There might be multiple Routers in
a single SC, and there will be multiple network devices in the gateway network namespace. As we
don't have a method to deterministically derive the required names in a conflict-free way, we
simply generate random names and attempt to create the veth devices. A successful creation means
that there were no conflicts, so we can inform the SCL API about the used names by updating the
status of the router from `pending` to `assigned`. If the controller somehow crashed during
the API update, we don't have to deal with the devices as they are not enabled, not connected
and not configured (IP addresses, ip routes, iptables). If a reboot happens or the SC of the
Router gets deleted, the devices will be deleted, too. If the device creation has failed,
we simply retry a few times.

This approach has the following advantages:
- It avoids complex logic and performance bottlenecks in the SCL API. If the latter were
  responsible to prevent conflicts, it would need to keep track of all used names, global
  ones (gateway netns) and local ones (for each SC).
- It does not require any controller state and cleanup logic.
- It makes it possible to run multiple L3 controllers on the same Node,

One drawback is that we need additional care in power outage scenarios: In those cases, we
must make sure that all `assigned` routers will be recreated before any new names will be
registered with the API.

#### All configuration happens inside the assigned state

For the security related reasons mentioned above, all configuration that as a whole put
the veth devices in a working condition must only happen if the Router entered the `assigned`
state.

#### SCL bridge creation and configuration during startup

If the SCL bridge is not present during startup, the controller will try to create it.
It will also assign the configured IP address if necessary and configure NATing to
the gateway device. This behavior might change in the future depending on the use
cases we want to enable.

### Limitations

- Currently, there is no central management of *external IPs*, yet. This has to be assigned
  by a trusted component (SCL API or another controller) to prevent conflicts in the future.
  Currently, users need to ensure that a) external IPs are in the same network as the
  *SCL bridge* and b) are unique.
- There is currently no support for updates of forwarded UDP or TCP ports. It is likely that
  at least new forwarding rules may be appended in the near future. As the controller operates in
  a stateless way and does not rely on watch events, removing forwarding rules (implemented 
  via iptables rules) is a bit difficult: One cannot simply flush and recreate the rules, as
  there might be multiple Routers within a singe SC, which must not disturb each other.
  Tracking all removed rules in dedicated "removed set" for each Router is however a feasible
  approach.

## Run-time dependencies

- Install `iproute2` and ensure that `ip` is included in the `$PATH`.
- Install `iptables` and ensure that it is included in the `$PATH`.
- Requires read (and if necessary write) permission for `/proc/sys/net/ipv4/ip_forward`.
- Start the controller with sufficient capabilities so that the
  aforementioned tools can be used successfully.

## Configuration

The controller can be configured using the configuration file `config/local_l3_net_ctrl.toml` or environment variables, which have higher precedence.
The configuration keys are listed below. When using environment variables, all keys must be capitalized and prefixed with `SCL_SNS_L3_NETWORK_CONTROLLER_`.

| Key                      | Description                                                                                                       | Default                         |
|--------------------------|-------------------------------------------------------------------------------------------------------------------|---------------------------------|
| `name`                   | Unique instance name.                                                                                             | `scl-local-l3-net-ctrl`         |
| `api_url`                | SCL API URL.                                                                                                      | `https://127.0.0.1:8008/api/v1` |
| `log_level`              | Minimum log event threshold. Must be `Off`, `Error`, `Warn`, `Info`, `Debug`, or `Trace`.                         | `Warn`                          |
| `watch_event_timeout_ms` | Timeout in milli seconds after which a full sync will be triggered if no watch event is observed meanwhile.       | `10000`                         |
| `gateway_netns_name`     | Optional network namespace name of the gateway. If not specified, the default namespace of the host will be used. | None                            |
| `gateway_name`           | Name of the gateway network interface within the gateway network namespace.                                       | None                            |
| `scl_bridge_name`        | Name of the SCL bridge in the gateway network namespace.                                                          | `scl-br`                        |
| `scl_bridge_ip`          | IPv4 address of the SCL bridge.                                                                                   | `192.168.168.1`                 |
| `scl_bridge_netmask`     | IPv4 netmask of the SCL bridge                                                                                    | `255.255.255.0`                 |
| `certificate_file`       | The file containing the PEM-encoded TLS root certificates to authenticate the SCL API.                            | `None`                          |
| `crl_file`               | The file containing a PEM-encoded certificate revocation list for server certificate verification.                | `None`                          |
| `client_cert_file`       | The file containing the PEM-encoded TLS client certificate for mTLS authentication.                               | `None`                          |
| `client_key_file`        | The file containing the PEM-encoded TLS client key for mTLS authentication.                                       | `None`                          |
