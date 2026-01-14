# SPDX-License-Identifier: EUPL-1.2
# Provides systemd service for node-l2-net-api.

{ config, pkgs, lib, ... }:

let

  cfg = config.services.scl.node-l2-net-api;

in

{
  options.services.scl.node-l2-net-api = {
    enable = lib.mkEnableOption "the Node's L2 network management API";

    ip = lib.mkOption {
      default = "0.0.0.0";
      type = lib.types.str;
      description = "IP address of the Node's L2 network management API.";
    };

    port = lib.mkOption {
      default = 9000;
      type = lib.types.ints.positive;
      description = "Listening TCP port of the Node's L2 network management API.";
    };

    openFirewall = lib.mkOption {
      default = false;
      type = lib.types.bool;
      description = "Open the configured TCP port of the Node's L2 network management API in the firewall.";
    };

    logLevel = lib.mkOption {
      default = "INFO";
      type = lib.types.enum [ "TRACE" "DEBUG" "INFO" "WARN" "ERROR" "OFF" ];
      description = "Any of TRACE, DEBUG, INFO, WARN, ERROR, OFF";
    };

    vlanGatewayInterfaceName = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "VLAN gateway interface name in the default network namespace. Required for multi-node setups.";
    };
  };

  # Implementation.
  config = lib.mkIf cfg.enable {

    environment.systemPackages = [
      pkgs.iproute2
    ];

    networking.firewall.allowedTCPPorts = lib.mkIf cfg.openFirewall [
      cfg.port
    ];

    systemd.services.node-l2-net-api = {
      description = "the Node's L2 network management API.";
      after = [ "network.target" ];
      wantedBy = [ "multi-user.target" ];
      serviceConfig.Restart = "always";
      environment = {
        NODE_L2_NET_API_ADDRESS = cfg.ip;
        NODE_L2_NET_API_PORT = "${toString cfg.port}";
        NODE_L2_NET_API_LOG_LEVEL = cfg.logLevel;
      } // lib.attrsets.optionalAttrs (cfg.vlanGatewayInterfaceName != null) {
        NODE_L2_NET_API_VLAN_GATEWAY_INTERFACE_NAME = cfg.vlanGatewayInterfaceName;
      };
      script = "exec ${pkgs.scl.node-l2-net-api}/bin/node-l2-net-api";
      path = [ pkgs.iproute2 ];
    };
  };
}
