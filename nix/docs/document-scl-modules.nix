# SPDX-License-Identifier: EUPL-1.2
# Generates markdown documentation from public SCL NixOS modules.

{ pkgs, stdenv }:

let
  registry-docs = pkgs.callPackage ./scl-module-to-markdown.nix {
    filter = "vm-image-registry";
    modules = [ ../modules/registry.nix ];
  };
  scl-api-docs = pkgs.callPackage ./scl-module-to-markdown.nix {
    filter = "api";
    modules = [ ../modules/scl-api.nix ];
  };
  scl-vm-ctrl-docs = pkgs.callPackage ./scl-module-to-markdown.nix {
    filter = "vm-ctrl";
    modules = [ ../modules/scl-vm-ctrl.nix ];
  };
  scl-local-l2-net-ctrl-docs = pkgs.callPackage ./scl-module-to-markdown.nix {
    filter = "local-l2-net-ctrl";
    modules = [ ../modules/scl-local-l2-net-ctrl.nix ];
  };
  scl-local-l3-net-ctrl-docs = pkgs.callPackage ./scl-module-to-markdown.nix {
    filter = "local-l3-net-ctrl";
    modules = [ ../modules/scl-local-l3-net-ctrl.nix ];
  };
  scl-local-vol-ctrl-docs = pkgs.callPackage ./scl-module-to-markdown.nix {
    filter = "local-vol-ctrl";
    modules = [ ../modules/scl-local-vol-ctrl.nix ];
  };
  scl-scheduler-ctrl-docs = pkgs.callPackage ./scl-module-to-markdown.nix {
    filter = "scheduler-ctrl";
    modules = [ ../modules/scl-scheduler-ctrl.nix ];
  };
  node-l2-net-api-docs = pkgs.callPackage ./scl-module-to-markdown.nix {
    filter = "node-l2-net-api";
    modules = [ ../modules/node-l2-net-api.nix ];
  };
  compute-api-docs = pkgs.callPackage ./scl-module-to-markdown.nix {
    filter = "computeApi";
    modules = [ ../modules/compute-api.nix ];
  };
in

stdenv.mkDerivation {
  name = "scl-modules-documentation";
  src = [ ];
  dontUnpack = true;
  buildPhase = ''
    install -m 662 ${registry-docs} registry.md
    install -m 662 ${scl-api-docs} api.md
    install -m 662 ${scl-vm-ctrl-docs} vm-ctrl.md
    install -m 662 ${scl-local-l2-net-ctrl-docs} local-l2-net-ctrl.md
    install -m 662 ${scl-local-l3-net-ctrl-docs} local-l3-net-ctrl.md
    install -m 662 ${scl-local-vol-ctrl-docs} local-vol-ctrl.md
    install -m 662 ${scl-scheduler-ctrl-docs} scheduler-ctrl.md
    install -m 662 ${node-l2-net-api-docs} node-l2-net-api.md
    install -m 662 ${compute-api-docs} compute-api.md
  '';
  #install -m 662 ${compute-api-docs} compute-api.md
  installPhase = ''
    mkdir $out
    mv *.md $out/
  '';
}
