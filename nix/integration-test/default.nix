# SPDX-License-Identifier: EUPL-1.2
{ lib, nixosModules, openapi-proxy, overlays, pkgs }:

let
  nixosLib = import (pkgs.path + "/nixos/lib") { };

  runTest = module: nixosLib.runTest {
    imports = [ module ];
    hostPkgs = pkgs;
    globalTimeout = 15 * 60; # = 15 minutes
    extraBaseModules = {
      imports = builtins.attrValues nixosModules ++ builtins.attrValues openapi-proxy.nixosModules;
      nixpkgs = {
        inherit pkgs;
        overlays = [
          overlays.default
          openapi-proxy.overlays.default
        ];
      };
    };
  };
in

{
  compute-api = runTest ./compute-api.nix;
  compute-api-direct = runTest ./compute-api-direct.nix;

  im-api-filter = runTest ./im-api-filter.nix;

  l2-net-api = runTest ./l2-net-api.nix;

  multinode =
    let
      multinode = pkgs.callPackage ./multinode { };
    in
    {
      sclctlVmLifecycle = runTest multinode.sclctlVmLifecycle;
      terraformVmLifecycle = runTest multinode.terraformVmLifecycle;
    };

  scl-api-crl = runTest ./scl-api-crl.nix;
}
