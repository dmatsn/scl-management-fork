# SPDX-License-Identifier: GPL-2.0-only
# The resulting provider can be used with terraform via `terraform init -plugin-dir ${out}`.

{ buildGoModule, hostPlatform, lib }:
let

  providerSourceAddress = "terraform.scl.example/seven/infrastructure";

  platform =
    if hostPlatform.isx86_64 then
      "linux_amd64"
    else if hostPlatform.isAarch64 then
      "linux_arm64"
    else abort "Platform '${hostPlatform}' is not supported";

  # We don't want to include the whole tf_provider folder as a build input
  # of this package. This filter avoids unnecessary rebuilds caused by
  # changes of (for the binary) unrelated files (say, the README.md or
  # even other build artifacts), which in turn enables more efficient
  # caching and therefore faster CI.
  #
  # See https://discourse.nixos.org/t/filtering-source-trees-with-nix-and-nixpkgs/19148#source-filtering-1
  # for an introduction.
  workspaceRegexes = [
    "^go\.mod"
    "^go\.sum"
    "^main\.go"
    "^internal.*"
    "^tools.*"
  ];

in
buildGoModule rec {
  pname = "tf-provider";
  version = "0.1.0";
  src = lib.sourceByRegex ../tf_provider workspaceRegexes;

  # Go dependency updates require this value to be updated, too.
  # (The new and "correct" value will be reported by nix-build in case of problems.)
  #
  # Set this to null if we ever decide to use the vendoring feature.
  # See https://nixos.org/manual/nixpkgs/stable/#ssec-language-go.
  #vendorSha256 = "sha256-0000000000000000000000000000000000000000000=";
  vendorHash = "sha256-fg3bZ4pBN7XDnlVbR1IiOU8pdf6nCMB9prV4mkADHY0=";

  postInstall = ''
    mkdir -p $out/${providerSourceAddress}/${version}/${platform}/
    cp $out/bin/terraform-provider-seven $out/${providerSourceAddress}/${version}/${platform}/terraform-provider-infrastructure
  '';
}
