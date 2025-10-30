# Local Volume Controller

Implements a controller that monitors volume objects of an SCL API instance and keeps local image files in sync with them.

## Configuration options

The controller can be configured using the configuration file `config/local_vol_ctrl.toml` or environment variables,
which have higher precedence. The configuration keys are listed below. When using environment variables,
all keys must be capitalized and prefixed with `SCL_LOCAL_VOL_CTRL_`.

| Key | Description | Default |
|---- | ----------- |---------|
|`name`| Unique instance name. | `scl-local-vol-ctrl` |
|`api_url`| SCL API URL. | `https://127.0.0.1:8008/api/v1` |
|`log_level`| Minimum log event threshold. Must be `Off`, `Error`, `Warn`, `Info`, `Debug`, or `Trace`. | `Warn` |
|`watch_event_timeout_ms`| Timeout in milli seconds after which a full sync will be triggered if no watch event is observed meanwhile. | `10000` |
|`volume_root_directory`| Root directory for created volume images | `/var/lib/scl` on Unix-like systems |
|`certificate_file`| The file containing the PEM-encoded TLS root certificates for authentication of the SCL API. | `None` |
|`crl_file`| The file containing a PEM-encoded certificate revocation list for server certificate verification. | `None` |
|`client_cert_file`| The file containing the PEM-encoded TLS client certificate for mTLS authentication. | `None` |
|`client_key_file`| The file containing the PEM-encoded TLS client key for mTLS authentication. | `None` |

## External dependencies

The following binaries have to be present in the storage controller's environment:

- `qemu-img` binary - resize volume images

## Features

- register an API object for the controller at the SCL API
- configure root directory for local images from an environment variable or a key in a TOML file
- configure SCL API URL from environment variables or keys in a TOML file
- deterministic image file names derived from separation context and volume name (`{context-name}_{volume-name}`)
- delete a volume's image file if a cleanup finalizer is on top of the finalizer queue
- create an image file for a volume if it doesn't exist yet
- report success or failure back to the SCL API as a modified volume object

## Limitations

- image format support is limited to raw images
