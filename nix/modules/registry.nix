# SPDX-License-Identifier: EUPL-1.2
# Provides systemd service for vm-image-registry (listening on
# port 9999).

{ config, pkgs, lib, ... }:

let

  cfg = config.services.scl.vm-image-registry;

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

    vmImages = lib.mkOption {
      default = [
        {
          url = "https://cloud-images.ubuntu.com/releases/22.04/release-20231211/ubuntu-22.04-server-cloudimg-amd64.img";
          hash = "sha256-bWrxfyjIldh+KQknJTcDh8Xhnv5X5YuW3FdP7tQkX4k=";
        }
      ];
      type = with lib.types; listOf (submodule {
        options = {
          url = lib.mkOption {
            type = str;
            description = "URL to download the image that will be served.";
          };
          hash = lib.mkOption {
            type = str;
            description = "Hash of the image.";
          };
        };
      });
      description = "VM images to serve within this registry.";
    };
  };

  # Implementation
  config = lib.mkIf cfg.enable {

    networking.firewall.allowedTCPPorts = lib.mkIf cfg.openFirewall [
      9999
    ];

    systemd.services.scl-vm-image-registry =
      let
        registry = (pkgs.callPackage ../misc/vm-image-registry.nix { inherit (cfg) vmImages; });
      in
      {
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
