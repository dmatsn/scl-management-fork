# SPDX-License-Identifier: GPL-2.0-only
# Provides the OpenAPI specification of the Node L2 Network API.
{ scl-debug, pkgs }:

pkgs.stdenv.mkDerivation rec {
  name = "node-l2-net-api-openapi.json";
  src = scl-debug;
  dontUnpack = true;
  buildPhase = ''${scl-debug}/bin/node-l2-net-api-oas-exporter --out-file ./openapi.json'';
  installPhase = ''cp openapi.json $out'';
}
