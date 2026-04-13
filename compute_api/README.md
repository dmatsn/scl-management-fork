# Compute API

## Configuration

### Run-time configuration options

The API server offers a variety of run-time configuration options. All options can be configured via environment variables only. All configuration keys (see table below) must be uppercased and prefixed with `COMPUTE_API_` in order to be detected.

#### API server configuration options

| Key               | Description                                                                               | Default                       |
|-------------------|-------------------------------------------------------------------------------------------|-------------------------------|
| `ADDRESS`         | IP address of Compute API.                                                                | `0.0.0.0`                     |
| `PORT`            | Listening port of Compute API.                                                            | `4242`                        |
| `LOG_LEVEL`       | Minimum log event threshold. Must be `OFF`, `ERROR`, `WARN`, `INFO`, `DEBUG`, or `TRACE`. | `INFO`                        |
| `VOLUME_DATA_DIR` | Where everything related to volumes gets stored.                                          | `/var/lib/compute-api/volumes`|

#### Cloud Hypervisor configuration options

All configuration keys (see table below) must be uppercased and prefixed with `COMPUTE_API_CLOUD_HYPERVISOR__`.

| Key                     | Description                                                              | Default                    |
|-------------------------|--------------------------------------------------------------------------|----------------------------|
| `RUNTIME_DIR`           | Base directory where the run-time data of all VMM instances are stored.  | `/run/compute-api/vms`     |
| `LOG_DIR`               | Base directory where the log files of all VMM instances are stored.      | `/var/log/compute-api/vms` |
| `DATA_DIR`              | Base directory where the persistent data of all VMM instances is stored. | `/var/lib/compute-api/vms` |
| `KERNEL_FIRMWARE`       | Path of the hypervisor kernel firmware.                                  | `./hypervisor-fw`          |
| `AUTO_ROLLBACK`         | Roll back changes automatically after live updates failed partially.     | `true`                     |
| `REDEPLOY_VMS_ON_START` | Reset VMM internally to avoid configuration drifts.                      | `true`                     |

## Compile-time feature flags

The Compute API offers several feature flags:

- `client` (enabled by default) provides a Rust client for the Compute API.
- `server` (enabled by default) provides the Compute API as documented above.
- With the `json-schema` feature, [`schemars::JsonSchema`](https://docs.rs/schemars/latest/schemars/trait.JsonSchema.html) will be derived for all Rust types that are exposed in the API (see [`src/dto.rs`](src/dto.rs)).
- With the feature `openapi` enabled, it is possible export the OpenAPI
  Specification of the service into a local `openapi.json` file via
  a feature-gated binary target `node-l2-net-api-oas-exporter` like
  this: `cargo run --bin compute-api-oas-exporter --features=openapi`.
