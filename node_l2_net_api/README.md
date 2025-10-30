# Node L2 API Service

This crate provides a service that allows users to manage
VLANs and tap devices connected to the latter on the host
where the service is running on.

## Configuration options

All options can be configured via `config/node_l2_net_api.toml` or environment variables.
When using environment variables, all configuration keys (see table below) must be
uppercased and prefixed with `NODE_L2_NET_API_` in order to be detected.

| Key                           | Description                                                                                                                                                                 | Default     |
|-------------------------------|-----------------------------------------------------------------------------------------------------------------------------------------------------------------------------|-------------|
| `address`                     | IP address of service.                                                                                                                                                      | `127.0.0.1` |
| `port`                        | Listening port of service.                                                                                                                                                  | `9000`      |
| `log_level`                   | Minimum log event threshold. Must be `OFF`, `ERROR`, `WARN`, `INFO`, `DEBUG`, or `TRACE`.                                                                                   | `INFO`      |
| `vlan_gateway_interface_name` | Existing network interface in the default network namespace that will be used to connect the same VLANs across multiple machines. Leave unspecified for single-node setups. | Undefined   |

## Network architecture

The API is implemented using regular linux networking functionality.

The following figure shows how the network setup of a Node looks like, when
the following resources have been created via the Node L2 Network API:

- a VLAN with the ID `3000`,
- two tap devices within VLAN `3000` named `tap123` and `tap456`.

Dashed boxes and lines indicate optional components for multi-node setups
that are created when `vlan_gateway_interface_name` was configured (in this
example with a value of `eth0`).

![Network architecture of the Node L2 Network API](./network-architecture.drawio.svg)

## Feature flags

- With `default` features, the service behaves as documented above.
- With the feature `openapi` enabled, it is possible export the OpenAPI 
  Specification of the service into a local `openapi.json` file via
  a feature-gated binary target `node-l2-net-api-oas-exporter` like
  this: `cargo run --bin node-l2-net-api-oas-exporter --features=openapi`.
