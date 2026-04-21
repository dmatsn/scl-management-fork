# SPDX-License-Identifier: EUPL-1.2
let
  sources = import ./nix/sources.nix;
  pkgs = import sources.nixpkgs {
    config = { allowUnfree = true; };
    overlays = [ (import sources.rust-overlay) ];
  };
  rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
in

pkgs.mkShell {
  name = "scl-management";

  buildInputs = with pkgs; [
    cloud-utils
    bash
    etcd_3_4
    git
    go
    jq
    niv
    nixpkgs-fmt
    openssl_3
    pkg-config
    protobuf
    qemu-utils
    ripgrep
    rust-analyzer
    rustToolchain
    shellcheck
    terraform
    util-linux
    zlib
  ];
}
