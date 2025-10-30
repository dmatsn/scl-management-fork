# SPDX-License-Identifier: GPL-2.0-only
# This file represent the default entry point for local development. It injects
# pinned dependencies into `./nix/outputs.nix` and adds some other attributes
# intended only for local development and CI.

{ system ? builtins.currentSystem }:

let
  sources = import ./nix/sources.nix;

  lib = import (sources.nixpkgs + "/lib");
  rust-overlay = import sources.rust-overlay;

  pkgs = import sources.nixpkgs {
    inherit system;
    # This is needed because terraform has an unfree license (‘bsl11’).
    config = { allowUnfree = true; };
  };

  crane = pkgs.callPackage sources.crane { };

  openapi-proxy = import "${sources."openapi-proxy"}/nix/outputs.nix" { inherit crane pkgs rust-overlay; };

  scl-mgmt = pkgs.callPackage ./nix/scl-management.nix { inherit crane; };

  outputs = import ./nix/outputs.nix {
    inherit crane openapi-proxy pkgs rust-overlay;
  };
in

rec {
  inherit (outputs) checks docs nixosModules overlays packages nixosSystemModules;
}
