# SPDX-License-Identifier: GPL-2.0-only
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
    rustToolchain
    shellcheck
    terraform
    util-linux
    zlib
  ];

  inputsFrom = [
    (import ./default.nix { }).docs.rendered
  ];
}
