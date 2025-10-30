# SPDX-License-Identifier: GPL-2.0-only
{ config, pkgs, lib, ... }:
let
  cfg = config.services.scl.vm-ctrl;
in
{
  # "User interface" for the service.
  options.services.scl.vm-ctrl = (
    import ./controller-options.nix { inherit lib; }
  ).options // { };

  # Implementation.
  config = lib.mkIf cfg.enable {

    environment.systemPackages = [
      pkgs.cloud-utils
    ];

    systemd.services.scl-vm-ctrl = {
      description = "SCL VM Controller";
      wantedBy = [ "multi-user.target" ];
      after = [ "scl-api.service" ]; # Useful if SCL API service runs on the same host.
      environment = {
        SCL_VM_CTRL_API_URL = "${cfg.apiHost}:${toString cfg.apiPort}/api/v1";
        SCL_VM_CTRL_LOG_LEVEL = cfg.logLevel;
        SCL_VM_CTRL_WATCH_EVENT_TIMEOUT_MS = toString cfg.watchEventTimeoutMS;
        SCL_VM_CTRL_CA_CERT_FILE = cfg.caCertFile;
        SCL_VM_CTRL_CRL_FILE = cfg.crlFile;
        SCL_VM_CTRL_CLIENT_CERT_FILE = cfg.clientCertFile;
        SCL_VM_CTRL_CLIENT_KEY_FILE = cfg.clientKeyFile;
      };
      serviceConfig.Restart = "always";
      serviceConfig.StartLimitIntervalSec = "10";
      serviceConfig.StartLimitBurst = "20";
      script = "exec ${pkgs.scl.vm-ctrl}/bin/scl-vm-ctrl";
      path = [
        pkgs.cloud-utils
      ];
    };
  };
}
