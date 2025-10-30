# SPDX-License-Identifier: GPL-2.0-only
{ pkgs, ... }:

let
  certs = pkgs.callPackage ../misc/generate-certificates { };
in

{
  name = "SCL-API Certificate Revocation List Test";

  nodes.sclApi = _: {
    services.scl.api = {
      enable = true;
      logLevel = "DEBUG";
      # Use the revoked certificate for all tests,
      # but only use client side CRL in some test cases
      tls.cert = "${certs}/scl-api-revoked.crt";
      tls.key = "${certs}/scl-api-revoked.key";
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
    programs.scl.sclctl = {
      enable = true;
      sclApiUrl = "https://127.0.0.1:8008/api/v1";
      tls = {
        # Do not configure crlFile because we want to test the server-side client certificate
        # validation without checking the server certificate on the client side.
        caCertFile = "${certs}/ca.crt";
        clientCertFile = "${certs}/sclctl.crt";
        clientKeyFile = "${certs}/sclctl.key";
      };
    };
  };

  testScript = ''
    # Helpers.
    start_all()

    print("Wait for required systemd services.")
    sclApi.wait_for_unit("multi-user.target")
    sclApi.wait_for_unit("scl-api.service")

    print("Wait until the SCL API port is open.")
    sclApi.wait_for_open_port(8008)

    print("Test sclctl with a valid certificate.")
    sclApi.succeed(
      "SCLCTL_CLIENT_CERT_FILE=${certs}/sclctl.crt "
      "SCLCTL_CLIENT_KEY_FILE=${certs}/sclctl.key "
      "sclctl vm list"
    )

    print("Test sclctl with a revoked certificate.")
    sclApi.fail(
      "SCLCTL_CLIENT_CERT_FILE=${certs}/sclctl-revoked.crt "
      "SCLCTL_CLIENT_KEY_FILE=${certs}/sclctl-revoked.key "
      "sclctl vm list"
    )

    print("Test sclctl server cert validation with CRL.")
    sclApi.fail(
      "SCLCTL_CLIENT_CERT_FILE=${certs}/sclctl.crt "
      "SCLCTL_CLIENT_KEY_FILE=${certs}/sclctl.key "
      "SCLCTL_CRL_FILE=${certs}/ca.crl "
      "sclctl vm list"
    )
  '';
}
