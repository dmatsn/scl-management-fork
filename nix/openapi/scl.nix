# SPDX-License-Identifier: GPL-2.0-only
# Provides the internal OpenAPI specification for the interface offered by the
# SCL API server.

{ scl-debug, pkgs }:

pkgs.stdenv.mkDerivation rec {
  name = "scl-openapi.json";
  nativeBuildInputs = with (pkgs); [
    jq
  ];

  src = scl-debug;
  dontUnpack = true;

  buildPhase = ''
    ${scl-debug}/bin/scl-api-oas-exporter --out-file ./openapi.json
  '';

  doCheck = true;
  checkPhase = ''
    echo "Comparing generated SCL OpenAPI against expected output ..."
    diff openapi.json ${./expected-scl-openapi.json}
  '';

  installPhase = ''
    cp openapi.json $out
  '';
}
