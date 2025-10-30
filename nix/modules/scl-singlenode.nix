# SPDX-License-Identifier: GPL-2.0-only
# Provides systemd service for scl-api. Includes etcd.

{ config, pkgs, lib, ... }:
let
  cfg = config.services.scl.singlenode;

  commonControllerOptions = {
    logLevel = cfg.logLevel;
    apiHost = "https://${cfg.api.url}";
    apiPort = cfg.api.port;
    crlFile = "${cfg.certs}/ca.crl";
  };

  # Almost the same as `lib.mkEnableOption` but default is true.
  mkEnableOption =
    name: lib.mkOption {
      default = true;
      example = false;
      type = lib.types.bool;
    };
in
{
  options.services.scl.singlenode = {
    enable = lib.mkEnableOption "SCL API & controllers";

    # Enabled by default
    logLevel = lib.mkOption {
      default = "WARN";
      type = lib.types.enum [ "OFF" "ERROR" "WARN" "INFO" "DEBUG" "TRACE" ];
      description = "Any of OFF, ERROR, WARN, INFO, DEBUG, TRACE";
    };

    api = {
      enable = mkEnableOption "SCL API";
      url = lib.mkOption {
        default = "api.seven.example";
        type = lib.types.str;
      };
      port = lib.mkOption {
        default = 8008;
        type = lib.types.port;
        description = "SCL API listening port";
      };
      openFirewall = lib.mkOption {
        default = false;
        type = lib.types.bool;
        description = "Open the configured TCP port of the SCL API service in the firewall.";
      };
    };

    certs = lib.mkOption {
      default = "${pkgs.callPackage ../misc/generate-certificates { }}";
      type = lib.types.str;
      description = "Path to a collection of certificates and keys to establish secured connection.";
    };

    # Enabled by default
    l2-net-ctrl.enable = mkEnableOption "SCL L2 network controller";

    # Enabled by default
    l3-net-ctrl = {
      enable = mkEnableOption "SCL L3 network controller";
      gatewayDeviceName = lib.mkOption {
        type = lib.types.str;
        default = "eth0";
      };
    };

    # Enabled by default
    scheduler-ctrl.enable = mkEnableOption "SCL scheduler controller";

    # Enabled by default
    vm-ctrl.enable = mkEnableOption "SCL VM controller";

    # Enabled by default
    vol-ctrl.enable = mkEnableOption "SCL volume controller";

    # Enabled by default
    vm-image-registry.enable = mkEnableOption "SCL VM image registry";
  };

  config = lib.mkIf cfg.enable {

    # Required to enable sclctl.
    environment = {
      systemPackages = [
        pkgs.scl.sclctl
      ];

      variables = {
        SCLCTL_API_URL = "https://${cfg.api.url}:${toString cfg.api.port}/api/v1";
        SCLCTL_CA_CERT_FILE = "${cfg.certs}/ca.crt";
        SCLCTL_CRL_FILE = "${cfg.certs}/ca.crl";
        SCLCTL_CLIENT_CERT_FILE = "${cfg.certs}/sclctl.crt";
        SCLCTL_CLIENT_KEY_FILE = "${cfg.certs}/sclctl.key";
      };
    };

    networking.extraHosts = "127.0.0.1 ${cfg.api.url}";

    services.scl = {
      api = {
        enable = cfg.api.enable;
        port = cfg.api.port;
        openFirewall = cfg.api.openFirewall;
        logLevel = cfg.logLevel;
        tls.cert = "${cfg.certs}/scl-api.crt";
        tls.key = "${cfg.certs}/scl-api.key";
        tls.caCert = "${cfg.certs}/ca.crt";
        tls.crlFile = "${cfg.certs}/ca.crl";
        db = {
          url = "https://${cfg.api.url}:2379";
          tls.cert = "${cfg.certs}/etcd.crt";
          tls.key = "${cfg.certs}/etcd.key";
          mtls.enable = true;
          mtls.cert = "${cfg.certs}/scl-api-etcd-client.crt";
          mtls.key = "${cfg.certs}/scl-api-etcd-client.key";
        };
      };

      scheduler-ctrl = commonControllerOptions // {
        enable = cfg.scheduler-ctrl.enable;
        caCertFile = "${cfg.certs}/ca.crt";
        clientCertFile = "${cfg.certs}/scl-scheduler-ctrl.crt";
        clientKeyFile = "${cfg.certs}/scl-scheduler-ctrl.key";
      };


      vm-ctrl = commonControllerOptions // {
        enable = cfg.vm-ctrl.enable;
        caCertFile = "${cfg.certs}/ca.crt";
        clientCertFile = "${cfg.certs}/scl-vm-ctrl.crt";
        clientKeyFile = "${cfg.certs}/scl-vm-ctrl.key";
      };

      local-l2-net-ctrl = commonControllerOptions // {
        enable = cfg.l2-net-ctrl.enable;
        caCertFile = "${cfg.certs}/ca.crt";
        clientCertFile = "${cfg.certs}/scl-local-l2-net-ctrl.crt";
        clientKeyFile = "${cfg.certs}/scl-local-l2-net-ctrl.key";
      };

      local-l3-net-ctrl = commonControllerOptions // {
        enable = cfg.l3-net-ctrl.enable;
        caCertFile = "${cfg.certs}/ca.crt";
        clientCertFile = "${cfg.certs}/scl-local-l3-net-ctrl.crt";
        clientKeyFile = "${cfg.certs}/scl-local-l3-net-ctrl.key";
        sclBrIpAddress = "192.168.168.1";
        sclBrIpNetmask = "255.255.255.0";
        gatewayDeviceName = cfg.l3-net-ctrl.gatewayDeviceName;
      };

      local-vol-ctrl = commonControllerOptions // {
        enable = cfg.vol-ctrl.enable;
        caCertFile = "${cfg.certs}/ca.crt";
        clientCertFile = "${cfg.certs}/scl-local-vol-ctrl.crt";
        clientKeyFile = "${cfg.certs}/scl-local-vol-ctrl.key";
      };

      vm-image-registry = {
        enable = cfg.vm-image-registry.enable;
        openFirewall = cfg.api.openFirewall;
      };
    };
  };
}
