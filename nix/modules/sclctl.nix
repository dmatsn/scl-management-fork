# SPDX-License-Identifier: GPL-2.0-only
{ config, lib, pkgs, ... }:
let
  cfg = config.programs.scl.sclctl;

  tlsOptions = lib.types.submodule {
    options = {
      caCertFile = lib.mkOption {
        type = lib.types.path;
        description = "CA certificate file.";
      };

      crlFile = lib.mkOption {
        type = with lib.types; nullOr path;
        default = null;
        description = "Certificate revocation list file.";
      };

      clientCertFile = lib.mkOption {
        type = lib.types.path;
        description = "Client certificate file.";
      };

      clientKeyFile = lib.mkOption {
        type = lib.types.str;
        description = "Client key file.";
      };
    };
  };
in
{
  options.programs.scl.sclctl = {
    enable = lib.mkEnableOption "SCL CLI";

    sclApiUrl = lib.mkOption {
      default = "http://localhost:8008/api/v1";
      type = lib.types.str;
      description = "URL of the SCL API";
    };

    tls = lib.mkOption {
      default = null;
      type = lib.types.nullOr tlsOptions;
      description = "TLS configuration.";
    };
  };

  config = lib.mkIf cfg.enable {
    environment = {
      systemPackages = with pkgs; [
        scl.sclctl
      ];

      variables = {
        SCLCTL_API_URL = cfg.sclApiUrl;
      } // lib.optionalAttrs (cfg.tls != null) {
        SCLCTL_CA_CERT_FILE = cfg.tls.caCertFile;
        SCLCTL_CLIENT_CERT_FILE = cfg.tls.clientCertFile;
        SCLCTL_CLIENT_KEY_FILE = cfg.tls.clientKeyFile;
      } // lib.optionalAttrs (cfg.tls.crlFile != null) {
        SCLCTL_CRL_FILE = cfg.tls.crlFile;
      };
    };
  };
}
