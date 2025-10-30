# SPDX-License-Identifier: GPL-2.0-only
{ lib, ... }:
{
  options = {
    enable = lib.mkEnableOption "Enables the controller";

    apiHost = lib.mkOption {
      default = "127.0.0.1";
      type = lib.types.str;
      description = "Host name or IP of the SCL API";
    };

    apiPort = lib.mkOption {
      default = 8008;
      type = lib.types.ints.positive;
      description = "TCP port of the SCL API";
    };

    caCertFile = lib.mkOption {
      type = lib.types.path;
      description = "PEM-encoded certificate file of the CA for mTLS authentication.";
    };

    crlFile = lib.mkOption {
      type = lib.types.path;
      description = "PEM-encoded certificate revocation list file.";
    };

    clientCertFile = lib.mkOption {
      type = lib.types.path;
      description = "PEM-encoded client certificate file for mTLS authentication.";
    };

    clientKeyFile = lib.mkOption {
      type = lib.types.str;
      description = "PEM-encoded client key file for mTLS authentication.";
    };

    logLevel = lib.mkOption {
      default = "WARN";
      type = lib.types.enum [ "OFF" "ERROR" "WARN" "INFO" "DEBUG" "TRACE" ];
      description = "Any of OFF, ERROR, WARN, INFO, DEBUG, TRACE";
    };

    watchEventTimeoutMS = lib.mkOption {
      default = 10000;
      type = lib.types.ints.positive;
      description = "Timeout in ms that triggers full synchronization if no related watch was observed";
    };
  };
}
