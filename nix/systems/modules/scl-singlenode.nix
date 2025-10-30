# SPDX-License-Identifier: GPL-2.0-only
{ config, lib, pkgs, ... }:
let
  sclApiUrl = "api.seven.example";
  sclApiPort = 8008;
  imApiPort = 4000;
  jwtDispenserPort = 2000;
  nodeApiPort = 9009;
  l2NetApiPort = 9000;
  computeApiPort = 4242;
  logLevel = "DEBUG";
  certs = "${pkgs.callPackage ../../misc/generate-certificates { }}";
in
{
  networking.usePredictableInterfaceNames = false;

  # Enables all SCL services at once.
  services.scl.singlenode = {
    enable = true;
    inherit certs logLevel;
  };

  # Terraform requires to add the certiticate to system configuration.
  security.pki.certificateFiles = [ "${certs}/ca.crt" ];

  # Enables the OpenAPI Proxy in front of the NodeAPI services
  services.openapi-proxy.services = {
    im-api = {
      inherit logLevel;
      ip = "0.0.0.0";
      port = imApiPort;
      openFirewall = true;
      jwtAuth = {
        enable = true;
        jwksUri = "http://${sclApiUrl}:${toString jwtDispenserPort}/jwk_set";
      };
      backends = [{
          matchingPatterns = [ "*" ];
          openApiFile = pkgs.scl.ima-openapi;
          uri = "https://127.0.0.1:${toString sclApiPort}";
          clientTls = {
            caFile = "${certs}/ca.crt";
            certFile = "${certs}/openapi-proxy.crt";
            keyFile = "${certs}/openapi-proxy.key";
        };
        }];
      serverTls = {
        caFile = "${certs}/ca.crt";
        certFile = "${certs}/openapi-proxy-server.crt";
        keyFile = "${certs}/openapi-proxy-server.key";
      };
    };
    node-api = {
      inherit logLevel;
      ip = "127.0.0.1";
      port = nodeApiPort;
      jwtAuth = {
        enable = true;
        jwksUri = "http://${sclApiUrl}:${toString jwtDispenserPort}/jwk_set";
      };
      backends = [
        {
          matchingPatterns = [ "network.${config.network.hostName}" ];
          openApiFile = pkgs.scl.l2NetOpenApi;
          uri = "http://127.0.0.1:${toString l2NetApiPort}";
        }
        {
          matchingPatterns = [ "compute.${config.network.hostName}" ];
          openApiFile = pkgs.scl.computeOpenApi;
          uri = "http://127.0.0.1:${toString computeApiPort}";
        }
      ];
      serverTls = {
        ca = "${certs}/ca.crt";
        cert = "${certs}/compute-node-1-api.crt";
        key = "${certs}/compute-node-1-api.key";
      };
    };
  };

  # Enable NodeAPI service
  services.scl.node-l2-net-api = {
    inherit logLevel;
    port = l2NetApiPort;
    enable = true;
  };

  services.scl.computeApi = {
    inherit logLevel;
    port = computeApiPort;
    enable = true;
  };

  # JWT Dispenser is used to mock keycloak.
  services.jwt-dispenser = {
    enable = true;
    ip = "0.0.0.0";
    port = jwtDispenserPort;
    openFirewall = true;
  };
}
