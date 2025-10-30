# SCL Management

## Purpose

This repository provides the core functionality of the *Separation Control Layer (SCL) Management*.
The SCL Management provides an API to (de)register nodes and to manage cloud resources within
separation contexts, which are referred to as *SCL Objects*.

## Documentation

Documentation for developers, integrators and operators, end-users is available in the repository.

To build the documentation, install [nix](https://nixos.org/download.html)
and run the following commands to view it at http://localhost:8001:

```sh
nix-build -A docs.rendered -o result-docs-rendered
nix-shell -p python3 --run 'python3 -m http.server --directory result-docs-rendered 8001'
```

## License

The SCL and OpenAPI Proxy code is provided under:

    SPDX-License-Identifier: GPL-2.0-only
