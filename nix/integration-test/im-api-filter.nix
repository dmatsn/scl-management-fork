# SPDX-License-Identifier: GPL-2.0-only
{ pkgs, ... }:

let
  certs = pkgs.callPackage ../misc/generate-certificates { };

  logLevel = "INFO";

  jwtDispenserPort = 2000;
  sclApiPort = 8008;
  openApiProxyPort = 4000;
in

{
  name = "InfrastructureManagmentAPI route filter and authorization test";

  nodes.imApiNode = {
    services.scl.api = {
      inherit logLevel;
      enable = true;
      port = sclApiPort;
      tls.cert = "${certs}/scl-api.crt";
      tls.key = "${certs}/scl-api.key";
      tls.caCert = "${certs}/ca.crt";
      tls.crlFile = "${certs}/ca.crl";
      db = {
        url = "https://127.0.0.1:2379";
        tls.cert = "${certs}/etcd.crt";
        tls.key = "${certs}/etcd.key";
        mtls.enable = true;
        mtls.cert = "${certs}/scl-api-etcd-client.crt";
        mtls.key = "${certs}/scl-api-etcd-client.key";
      };
    };

    # JWT Dispenser is used to mock keycloak.
    services.jwt-dispenser = {
      enable = true;
      ip = "0.0.0.0";
      port = jwtDispenserPort;
    };

    services.openapi-proxy.services.im-api = {
      inherit logLevel;
      ip = "0.0.0.0";
      port = openApiProxyPort;
      jwtAuth = {
        enable = true;
        jwksUri = "http://imApiNode:${toString jwtDispenserPort}/jwk_set";
      };
      serverTls = {
        caFile = "${certs}/ca.crt";
        certFile = "${certs}/openapi-proxy-server.crt";
        keyFile = "${certs}/openapi-proxy-server.key";
      };

      backends = [{
          matchingPatterns = [ "*" ];
          openApiFile = pkgs.scl.ima-openapi;
          uri = "https://imApiNode:${toString sclApiPort}";
          clientTls = {
            caFile = "${certs}/ca.crt";
            certFile = "${certs}/openapi-proxy.crt";
            keyFile = "${certs}/openapi-proxy.key";
          };
        }];
    };

  };

  testScript = ''
    # Wait for node and services
    imApiNode.wait_for_unit("multi-user.target")
    imApiNode.wait_for_unit("scl-api.service")
    imApiNode.wait_for_unit("openapi-proxy@im-api.service")
    imApiNode.wait_for_unit("jwt-dispenser.service")

    import json

    def access_token_for_sc(sc):
      data = json.dumps({ "scid": sc, "scope": "none" })
      return imApiNode.succeed(
        "curl --silent http://imApiNode:${toString jwtDispenserPort}/token "
        "-H 'content-type: application/json' "
        "-d '{}'".format(data)
      ).strip()

    token_a = access_token_for_sc("a")
    token_b = access_token_for_sc("b")
    curl_cmd = "curl --cacert ${certs}/ca.crt -o /dev/null -s -w \"%{http_code}\n\""
    oap_url = "https://imApiNode:${toString openApiProxyPort}"

    authorized_paths = [
      "/api/v1/scs/{sc_name}/routers",
      "/api/v1/scs/{sc_name}/routers/example",
      "/api/v1/scs/{sc_name}",
      "/api/v1/scs/{sc_name}/vms",
      "/api/v1/scs/{sc_name}/vms/example",
      "/api/v1/scs/{sc_name}/volumes",
      "/api/v1/scs/{sc_name}/volumes/example"
    ]

    for path in authorized_paths:
      path = path.format(sc_name="a")

      # Valid token but resource was not found.
      output = imApiNode.succeed(f"{curl_cmd} {oap_url}{path} --oauth2-bearer {token_a}")
      assert "404" in output

      # Invalid token, therefore permission denied.
      output = imApiNode.succeed(f"{curl_cmd} {oap_url}{path} --oauth2-bearer {token_b}")
      assert "403" in output
  '';
}
