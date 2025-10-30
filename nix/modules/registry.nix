# SPDX-License-Identifier: GPL-2.0-only
# Provides systemd service for vm-image-registry (listening on
# port 9999).

{ config, pkgs, lib, ... }:

let

  cfg = config.services.scl.vm-image-registry;
  registry = (pkgs.callPackage ../misc/vm-image-registry.nix { });

in

{
  # "User interface" for the service
  options.services.scl.vm-image-registry = {
    enable = lib.mkEnableOption "VM image registry service";

    openFirewall = lib.mkOption {
      default = false;
      type = lib.types.bool;
      description = "Open the configured TCP port of the registry service in the firewall.";
    };
  };

  # Implementation
  config = lib.mkIf cfg.enable {

    networking.firewall.allowedTCPPorts = lib.mkIf cfg.openFirewall [
      9999
    ];

    systemd.services.scl-vm-image-registry = {
      description = "VM image registry service";
      wantedBy = [ "multi-user.target" ];
      serviceConfig = {
        Restart = "always";
        WorkingDirectory = "${registry}";
      };
      script = "exec ${registry}/registry";
    };
  };
}
