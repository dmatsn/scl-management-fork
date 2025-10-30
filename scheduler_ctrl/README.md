# Scheduler

This crate provides the scheduler controller, which processes all VM objects periodically and tries to
assign VMs with a status of not assigned to a Node with sufficient resources. The controller uses a
first-fit algorithm to schedule VMs.

## Configuration options

The controller can be configured using the configuration file `config/scheduler_ctrl.toml` or environment variables,
which have higher precedence. The configuration keys are listed below. When using environment variables,
all keys must be capitalized and prefixed with `SCL_SCHEDULER_CTRL`.

| Key | Description | Default |
|---- | ----------- |---------|
|`name`| Unique instance name. | `scheduler` |
|`api_url`| SCL API URL. | `https://127.0.0.1:8008/api/v1` |
|`log_level`| Minimum log event threshold. Must be `Off`, `Error`, `Warn`, `Info`, `Debug`, or `Trace`. | `Info` |
|`watch_event_timeout_ms`| Timeout in milli seconds after which a full sync will be triggered if no watch event is observed meanwhile. | `10000` |
|`certificate_file`| The file containing the PEM-encoded TLS root certificates for authentication of the SCL API. | `None` |
|`crl_file`| The file containing a PEM-encoded certificate revocation list for server certificate verification. | `None` |
|`client_cert_file`| The file containing the PEM-encoded TLS client certificate for mTLS authentication. | `None` |
|`client_key_file`| The file containing the PEM-encoded TLS client key for mTLS authentication. | `None` |
