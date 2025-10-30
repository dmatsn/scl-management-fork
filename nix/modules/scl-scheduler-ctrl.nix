# SPDX-License-Identifier: GPL-2.0-only
# Provides systemd service the scl-scheduler-ctrl.

{ config, pkgs, lib, ... }:
let
  cfg = config.services.scl.scheduler-ctrl;
in
{
  # "User interface" for the service.
  options.services.scl.scheduler-ctrl = (
    import ./controller-options.nix { inherit lib; }
  ).options // { };

  # Implementation.
  config = lib.mkIf cfg.enable {

    systemd.services.scl-scheduler-ctrl = {
      description = "SCL Scheduler Controller";
      wantedBy = [ "multi-user.target" ];
      after = [ "scl-api.service" ];
      environment = {
        SCL_SCHEDULER_CTRL_API_URL = "${cfg.apiHost}:${toString cfg.apiPort}/api/v1";
        SCL_SCHEDULER_CTRL_CA_CERT_FILE = cfg.caCertFile;
        SCL_SCHEDULER_CTRL_CRL_FILE = cfg.crlFile;
        SCL_SCHEDULER_CTRL_CLIENT_CERT_FILE = cfg.clientCertFile;
        SCL_SCHEDULER_CTRL_CLIENT_KEY_FILE = cfg.clientKeyFile;
      };
      serviceConfig.Restart = "always";
      script = "exec ${pkgs.scl.scheduler-ctrl}/bin/scl-scheduler-ctrl";
    };
  };
}
