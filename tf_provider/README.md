# Terraform Provider for the Infrastructure Management API

The Infrastructure Management Terraform provider is a plugin for [Terraform](https://www.terraform.io/) that enables the lifecycle management of resources from the Infrastructure Management API.

## Requirements

- [Terraform](https://www.terraform.io/downloads.html) >= 1.23.x
- [Go](https://golang.org/doc/install) >= 1.16

## Usage

Require as `terraform.scl.example/seven/infrastructure`.

- Generate user documentation by calling `make gen-docs`.
- See [`examples/composite/resource.tf`](./examples/composite/resource.tf) for a
  combined example.

### Authentication

API authentication is optional. It is highly recommended setting authentication tokens or keys via environment variables.

| Mechanism | Environment Variable Name | Provider config field |
| --------- | ------------------------- | --------------------- |
| Bearer Token | `SCL_TF_PROVIDER_BEARER_TOKEN` | `bearer_token` |

Note: There is no built-in mechanism to acquire or refresh access tokens. If the token expires while Terraform is running, all subsequent request will fail. This may affect long-running operations.

### Use via Local Installation

Run `make install-dev`.

This will build the provider binary and copy it to Terraform's local provider cache so the Terraform CLI can pick it up. Note that the cache path is currently hardcoded for Linux systems on x86_64 processor architectures. For details on local installation, see [the relevant section in the Hashicups provider tutorial][hashicups-install].

You can then run CLI commands in your configuration directories and the CLI should find the provider.

[hashicups-install]: https://learn.hashicorp.com/tutorials/terraform/provider-use?in=terraform/providers#install-hashicups-provider

### Use via nix

- Build the nix package with `nix-build ../default.nix -A scl-tf-provider`.
- Then use it with terraform (e.g. after entering `nix-shell ../shell.nix`):
  `terraform init -plugin-dir result`

## Development

[CONTRIBUTING.md](./CONTRIBUTING.md) provides general information about the provider implementation, as well as guidance related to most common maintenance tasks.

Activate `nix-shell ../shell.nix`.

To compile the provider, run `go build`.

To format the code, run `make fmt`.

To generate or update the provider documentation, run `make gen-docs`.

In order to run the full suite of Acceptance tests, run `make testacc`. (_not implemented yet_)

### Adding Dependencies

This provider uses [Go modules](https://github.com/golang/go/wiki/Modules).

To add a new dependency `github.com/author/dependency`, run:

```
go get github.com/author/dependency
go mod tidy
```

As we currently do not use the Go vendoring feature, the final and aggregated
dependency checksum in [`../nix/tf-provider.nix`](../nix/tf-provider.nix) needs
to be updated as well. This can be achieved by temporarily replacing the
current `vendorSha256` value with a different SHA256 value and running `nix-build`
as documented above. The latter will tell us the "right" SHA256 it computed,
which should be the final `vendorSha256` value. Running `nix-build` again should
now succeed.

## Troubleshooting

### Terraform Commands Fail after Changes to the Provider

If you have initialized a configuration directory with `terraform init`, making changes to and re-installing the provider will fail subsequent `terraform` runs because the binary checksums don't match anymore. In this case, you'll have to delete the lockfile, plugin cache and initialize again:

```sh
rm -rf .terraform .terraform.lock.hcl
terraform init
```
