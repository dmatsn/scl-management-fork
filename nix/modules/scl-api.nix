# SPDX-License-Identifier: GPL-2.0-only
# Provides systemd service for scl-api. Includes etcd.

{ config, pkgs, lib, ... }:

let

  cfg = config.services.scl.api;

in

{

  # "User interface" for the service.
  options.services.scl.api = {
    enable = lib.mkEnableOption "SCL API service with etcd";

    ip = lib.mkOption {
      default = "0.0.0.0";
      type = lib.types.str;
      description = "IP address of the SCL API.";
    };

    port = lib.mkOption {
      default = 8008;
      type = lib.types.port;
      description = "TCP port of the SCL API";
    };

    tls = with lib.types; {
      caCert = lib.mkOption {
        type = nullOr path;
        default = null;
        description = "Path of the PEM-encoded CA certificate";
      };

      cert = lib.mkOption {
        type = nullOr path;
        default = null;
        description = "Path of the PEM-encoded SCL API TLS certificate";
      };

      key = lib.mkOption {
        type = nullOr str;
        default = null;
        description = "Path of the PEM-encoded SCL API TLS key";
      };

      mtls = lib.mkOption {
        type = bool;
        default = true;
        description = "Enforce mTLS client authentication";
      };

      crlFile = lib.mkOption {
        type = nullOr path;
        default = null;
        description = "Path of the PEM-encoded certificate revocation list (CRL) file";
      };
    };

    db = with lib.types; {
      url = lib.mkOption {
        default = "https://api.seven.example:2379";
        type = str;
        description = "DB URI. Make sure to specify http / https according to your setup";
      };

      mtls = {
        enable = lib.mkEnableOption "Enables mTLS client authentication for the database";
        cert = lib.mkOption {
          type = nullOr path;
          default = null;
          description = "Path of the PEM-encoded mTLS client cert";
        };
        key = lib.mkOption {
          type = nullOr str;
          default = null;
          description = "Path of the PEM-encoded mTLS client key";
        };
      };

      tls = {
        cert = lib.mkOption {
          type = nullOr path;
          default = null;
          description = "Path of the PEM-encoded etcd TLS certificate";
        };
        key = lib.mkOption {
          type = nullOr str;
          default = null;
          description = "Path of the PEM-encoded etcd TLS key";
        };
      };
    };

    openFirewall = lib.mkOption {
      default = false;
      type = lib.types.bool;
      description = "Open the configured TCP port of the SCL API service in the firewall.";
    };

    logLevel = lib.mkOption {
      default = "INFO";
      type = lib.types.enum [ "OFF" "ERROR" "WARN" "INFO" "DEBUG" "TRACE" ];
      description = "Any of OFF ERROR WARN INFO DEBUG TRACE";
    };
  };

  # Implementation.
  config = lib.mkIf cfg.enable {

    networking.firewall.allowedTCPPorts = lib.mkIf cfg.openFirewall [
      cfg.port
    ];

    # Required service.
    services.etcd = {
      enable = true;
      listenClientUrls = [ "https://0.0.0.0:2379" ];
      clientCertAuth = cfg.db.mtls.enable;
      trustedCaFile = cfg.tls.caCert;
      certFile = cfg.db.tls.cert;
      keyFile = cfg.db.tls.key;
    };

    systemd.services.scl-api = {
      description = "SCL API";
      wantedBy = [ "multi-user.target" ];
      after = [ "etcd.service" ];
      environment = {
        SCL_API_ADDRESS = cfg.ip;
        SCL_API_PORT = "${toString cfg.port}";
        SCL_API_DB_URL = cfg.db.url;
        SCL_API_CA_CERT = cfg.tls.caCert;
        SCL_API_TLS = ''{certs=${cfg.tls.cert},key=${cfg.tls.key},crl_path=${cfg.tls.crlFile},mutual={mandatory=${lib.boolToString cfg.tls.mtls},ca_certs=${cfg.tls.caCert}}}'';
        SCL_API_LOG_LEVEL = cfg.logLevel;
      } // lib.attrsets.optionalAttrs cfg.db.mtls.enable {
        SCL_API_DB_MTLS = ''{cert=${cfg.db.mtls.cert},key=${cfg.db.mtls.key}}'';
      };
      serviceConfig.Restart = "always";
      script = "exec ${pkgs.scl.api}/bin/scl-api";
    };
  };
}
