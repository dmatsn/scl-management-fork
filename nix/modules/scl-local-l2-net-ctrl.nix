# SPDX-License-Identifier: GPL-2.0-only
# Provides systemd services for scl-local-l2-net-ctrl.

{ config, pkgs, lib, ... }:

let
  cfg = config.services.scl.local-l2-net-ctrl;
in
{
  # "User interface" for the service.
  options.services.scl.local-l2-net-ctrl = (
    import ./controller-options.nix { inherit lib; }
  ).options // { };

  # Implementation.
  config = lib.mkIf cfg.enable {

    systemd.services.scl-local-l2-net-ctrl = {
      description = "SCL local L2 network controller for single-node setups";
      wantedBy = [ "multi-user.target" ];
      after = [ "scl-api.service" "node-l2-net-api.service" ]; # Useful if SCL and Node API services run on the same host.
      environment = {
        SCL_LOCAL_L2_NET_CTRL_API_URL = "${cfg.apiHost}:${toString cfg.apiPort}/api/v1";
        SCL_LOCAL_L2_NET_CTRL_LOG_LEVEL = cfg.logLevel;
        SCL_LOCAL_L2_NET_CTRL_WATCH_EVENT_TIMEOUT_MS = toString cfg.watchEventTimeoutMS;
        SCL_LOCAL_L2_NET_CTRL_CA_CERT_FILE = cfg.caCertFile;
        SCL_LOCAL_L2_NET_CTRL_CRL_FILE = cfg.crlFile;
        SCL_LOCAL_L2_NET_CTRL_CLIENT_CERT_FILE = cfg.clientCertFile;
        SCL_LOCAL_L2_NET_CTRL_CLIENT_KEY_FILE = cfg.clientKeyFile;
      };
      serviceConfig.Restart = "always";
      serviceConfig.StartLimitIntervalSec = "10";
      serviceConfig.StartLimitBurst = "20";
      script = "exec ${pkgs.scl.local-l2-net-ctrl}/bin/scl-local-l2-net-ctrl";
    };
  };
}
