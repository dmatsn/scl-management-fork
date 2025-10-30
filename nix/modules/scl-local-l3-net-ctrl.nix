# SPDX-License-Identifier: GPL-2.0-only
# Provides systemd services for scl-local-l3-net-ctrl.

{ config, pkgs, lib, ... }:

let
  cfg = config.services.scl.local-l3-net-ctrl;
in
{
  # "User interface" for the service.
  options.services.scl.local-l3-net-ctrl = (
    import ./controller-options.nix { inherit lib; }
  ).options // {

    sclBrIpAddress = lib.mkOption {
      default = "192.168.168.1";
      type = lib.types.str;
      description = "IP address of the SCL bridge in the gateway network namespace";
    };

    sclBrIpNetmask = lib.mkOption {
      default = "255.255.255.0";
      type = lib.types.str;
      description = "IP netmask of the SCL bridge in the gateway network namespace";
    };

    gatewayDeviceName = lib.mkOption {
      type = lib.types.str;
      description = "Gateway device name in the gateway network namespace";
    };
  };

  # Implementation.
  config = lib.mkIf cfg.enable {

    environment.systemPackages = [
      pkgs.iproute2
    ];

    systemd.services.scl-local-l3-net-ctrl = {
      description = "SCL L3 network controller for single-node setups";
      wantedBy = [ "multi-user.target" ];
      after = [ "scl-api.service" ]; # Useful if SCL API service runs on the same host.
      environment = {
        SCL_LOCAL_L3_NET_CTRL_API_URL = "${cfg.apiHost}:${toString cfg.apiPort}/api/v1";
        SCL_LOCAL_L3_NET_CTRL_LOG_LEVEL = cfg.logLevel;
        SCL_LOCAL_L3_NET_CTRL_WATCH_EVENT_TIMEOUT_MS = toString cfg.watchEventTimeoutMS;
        SCL_LOCAL_L3_NET_CTRL_CA_CERT_FILE = cfg.caCertFile;
        SCL_LOCAL_L3_NET_CTRL_CRL_FILE = cfg.crlFile;
        SCL_LOCAL_L3_NET_CTRL_CLIENT_CERT_FILE = cfg.clientCertFile;
        SCL_LOCAL_L3_NET_CTRL_CLIENT_KEY_FILE = cfg.clientKeyFile;
        SCL_LOCAL_L3_NET_CTRL_SCL_BRIDGE_NAME = "scl-br";
        SCL_LOCAL_L3_NET_CTRL_SCL_BRIDGE_IP = cfg.sclBrIpAddress;
        SCL_LOCAL_L3_NET_CTRL_SCL_BRIDGE_NETMASK = cfg.sclBrIpNetmask;
        SCL_LOCAL_L3_NET_CTRL_GATEWAY_NAME = cfg.gatewayDeviceName;
      };
      serviceConfig.Restart = "always";
      serviceConfig.StartLimitIntervalSec = "10";
      serviceConfig.StartLimitBurst = "20";
      script = "exec ${pkgs.scl.local-l3-net-ctrl}/bin/scl-local-l3-net-ctrl";
      path = [ pkgs.iproute2 pkgs.iptables ];
    };
  };
}
