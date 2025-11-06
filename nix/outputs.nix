# SPDX-License-Identifier: GPL-2.0-only
{ crane, openapi-proxy, pkgs, rust-overlay }:

let
  extendedPkgs = pkgs.extend rust-overlay;

  inherit (extendedPkgs) callPackage;

  scl-mgmt = callPackage ./scl-management.nix { inherit crane; };
  scl-tf-provider = callPackage ./tf-provider.nix { };
in

rec {
  nixosModules = import ./modules;
  nixosSystemModules = import ./systems;

  packages = scl-mgmt.packages // {
    tf-provider = scl-tf-provider;
  };

  docs = callPackage ./docs { inherit scl-mgmt scl-tf-provider; };

  checks = {
    inherit (callPackage ./checks { }) docs shellcheck gofmt nixpkgs-fmt;

    scl-management = { inherit (scl-mgmt) clippy coverage fmt test; };

    integrationTests = callPackage ./integration-test {
      inherit openapi-proxy overlays nixosModules;
      pkgs = pkgs.extend overlays.default;
    };
  };

  overlays = {
    default = _final: _prev: {
      scl = packages // {
        l2NetOpenApi = docs.openapi.l2-net-api;
        computeOpenApi = docs.openapi.compute-api;
        ima-openapi = docs.openapi.im-api;
      };
    };
  };
}
