# SPDX-License-Identifier: GPL-2.0-only
# Provides systemd service for scl-local-vol-ctrl.

{ config, pkgs, lib, ... }:

let
  cfg = config.services.scl.local-vol-ctrl;
in
{
  # "User interface" for the service.
  options.services.scl.local-vol-ctrl = (
    import ./controller-options.nix { inherit lib; }
  ).options // { };

  # Implementation.
  config = lib.mkIf cfg.enable {

    environment.systemPackages = [
      pkgs.qemu-utils
      pkgs.util-linux
    ];

    systemd.services.scl-local-vol-ctrl = {
      description = "SCL Local Storage Controller.";
      wantedBy = [ "multi-user.target" ];
      after = [ "scl-api.service" ]; # Useful if SCL API service runs on the same host.
      environment = {
        SCL_LOCAL_VOL_CTRL_API_URL = "${cfg.apiHost}:${toString cfg.apiPort}/api/v1";
        SCL_LOCAL_VOL_CTRL_LOG_LEVEL = cfg.logLevel;
        SCL_LOCAL_VOL_CTRL_WATCH_EVENT_TIMEOUT_MS = toString cfg.watchEventTimeoutMS;
        SCL_LOCAL_VOL_CTRL_CA_CERT_FILE = cfg.caCertFile;
        SCL_LOCAL_VOL_CTRL_CRL_FILE = cfg.crlFile;
        SCL_LOCAL_VOL_CTRL_CLIENT_CERT_FILE = cfg.clientCertFile;
        SCL_LOCAL_VOL_CTRL_CLIENT_KEY_FILE = cfg.clientKeyFile;
      };
      serviceConfig.Restart = "always";
      serviceConfig.StartLimitIntervalSec = "10";
      serviceConfig.StartLimitBurst = "20";
      script = "exec ${pkgs.scl.local-vol-ctrl}/bin/scl-local-vol-ctrl";
      path = [ pkgs.qemu-utils pkgs.util-linux ];
    };
  };
}
