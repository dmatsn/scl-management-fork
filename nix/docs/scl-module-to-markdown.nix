# SPDX-License-Identifier: GPL-2.0-only
# Helper to generate the markdown documentation for a given NixOS module.
{ pkgs, lib, nixosOptionsDoc, system, groupFilter ? "scl", filter, modules }:
let
  nixosModulesEval = import "${pkgs.path}/nixos/lib/eval-config.nix" {
    inherit modules;
  };

  accessNestedMember = { data, memberPath }:
    let
      memberSegments = builtins.filter builtins.isString (builtins.split "\\." memberPath);
      recursiveAccess = data: memberSegments:
        if builtins.length memberSegments == 0 then data
        else recursiveAccess (data.${builtins.head memberSegments}) (builtins.tail memberSegments);
    in
    recursiveAccess data memberSegments;

  filteredServices = {
    services = lib.filterAttrs
      (n: _: lib.strings.hasPrefix filter n)
      (accessNestedMember { data = nixosModulesEval.options.services; memberPath = groupFilter; });
  };

  filteredOptions = nixosOptionsDoc {
    options = filteredServices;
  };
in
filteredOptions.optionsCommonMark
