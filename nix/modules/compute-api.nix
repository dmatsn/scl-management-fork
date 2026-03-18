# SPDX-License-Identifier: EUPL-1.2
{ config, pkgs, lib, ... }:
let
  cfg = config.services.scl.computeApi;

  cloud-hypervisor-firmware = (pkgs.callPackage ../misc/cloud-hypervisor-rust-firmware.nix { });
  cloud-hypervisor-bin = (pkgs.callPackage ../misc/cloud-hypervisor.nix { });
in
{
  # "User interface" for the service.
  options.services.scl.computeApi = {
    enable = lib.mkEnableOption "ComputeAPI service";

    ip = lib.mkOption {
      default = "0.0.0.0";
      type = lib.types.str;
      description = "IP address of the ComputeAPI.";
    };

    port = lib.mkOption {
      default = 4242;
      type = lib.types.ints.positive;
      description = "Listening TCP port of the ComputeAPI.";
    };

    openFirewall = lib.mkOption {
      default = false;
      type = lib.types.bool;
      description = "Open the configured TCP port of the ComputeAPI in the firewall.";
    };

    logLevel = lib.mkOption {
      default = "INFO";
      type = lib.types.enum [ "TRACE" "DEBUG" "INFO" "WARN" "ERROR" "OFF" ];
      description = "Any of TRACE, DEBUG, INFO, WARN, ERROR, OFF";
    };

    autoRollback = lib.mkOption {
      default = true;
      type = lib.types.bool;
      description = "Roll back changes automatically after live updates failed partially.";
    };

    redeployVmsOnStart = lib.mkOption {
      default = true;
      type = lib.types.bool;
      description = "Reset VMM internally to avoid configuration drifts.";
    };
  };

  config = lib.mkIf cfg.enable {
    networking.firewall.allowedTCPPorts = lib.mkIf cfg.openFirewall [
      cfg.port
    ];

    systemd.services.compute-api = {
      description = "Compute API";
      after = [ "network.target" ];
      wantedBy = [ "multi-user.target" ];
      environment = {
        COMPUTE_API_ADDRESS = cfg.ip;
        COMPUTE_API_PORT = "${toString cfg.port}";
        COMPUTE_API_LOG_LEVEL = cfg.logLevel;
        COMPUTE_API_CLOUD_HYPERVISOR__KERNEL_FIRMWARE = "${cloud-hypervisor-firmware}/hypervisor-fw";
        COMPUTE_API_CLOUD_HYPERVISOR__AUTO_ROLLBACK = lib.boolToString cfg.autoRollback;
        COMPUTE_API_CLOUD_HYPERVISOR__REDEPLOY_VMS_ON_START = lib.boolToString cfg.redeployVmsOnStart;
      };

      serviceConfig.Restart = "always";
      unitConfig.StartLimitIntervalSec = "10";
      unitConfig.StartLimitBurst = "20";
      script = "exec ${pkgs.scl.compute-api}/bin/compute-api";
      path = [
        pkgs.cloud-utils
        "${pkgs.coreutils}/bin/kill"
        pkgs.iproute2
        pkgs.qemu-utils
        cloud-hypervisor-bin
      ];
    };
  };
}
