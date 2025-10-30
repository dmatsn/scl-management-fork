# SPDX-License-Identifier: GPL-2.0-only
{ bash, lib, openssl, stdenv }:

stdenv.mkDerivation {
  name = "generate-certificates";

  nativeBuildInputs = [
    bash
    openssl
  ];

  src = lib.sourceByRegex ./. [
    "generate-certificates.sh"
    "ca.cnf"
    "client.cnf"
    "server.cnf"
  ];

  buildPhase = ''
    bash generate-certificates.sh
  '';

  installPhase = ''
    mkdir -p $out
    mv certs/*{.crt,.key,.id,.crl} $out
  '';
}
