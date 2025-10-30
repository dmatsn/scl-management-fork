# VM Controller

This crate contains the VM controller of the SCL management. It listens for all VM update events and performs regular synchronization to drive the current state towards the target state of the SCL API by sending HTTP requests to the Compute API endpoint of the Node API.

## Configuration options

The controller can be configured using the configuration file `config/vm_ctrl.toml` or by corresponding environment variables, which have higher precedence. The configuration keys are listed below. When using environment variables, all keys must be capitalized and prefixed with `SCL_VM_CTRL_`.

### General options

| Key | Description | Default |
|---- | ----------- |---------|
|`name`| Unique instance name. | `scl-vm-ctrl` |
|`api_url`| SCL API URL. | `https://127.0.0.1:8008/api/v1` |
|`log_level`| Minimum log event threshold. Must be `Off`, `Error`, `Warn`, `Info`, `Debug`, or `Trace`. | `Info` |
|`log_directory`| Directory where the log files of the hypervisor instances are created | `/var/log/scl` on Unix-like systems |
|`watch_event_timeout_ms`| Timeout in milli seconds after which a full sync will be triggered if no watch event is observed meanwhile. | `10000` |
|`certificate_file`| The file that contains the TLS root certificates to authenticate the SCL API. | `./config/certs/certs.pem` |
|`certificate_file`| The file containing the PEM-encoded TLS root certificates for authentication of the SCL API. | `None` |
|`crl_file`| The file containing a PEM-encoded certificate revocation list for server certificate verification. | `None` |
|`client_cert_file`| The file containing the PEM-encoded TLS client certificate for mTLS authentication. | `None` |
|`client_key_file`| The file containing the PEM-encoded TLS client key for mTLS authentication. | `None` |
