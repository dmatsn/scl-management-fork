# SPDX-License-Identifier: GPL-2.0-only
# Provides the OpenAPI specification of the Compute API.
{ scl-debug, pkgs }:

pkgs.stdenv.mkDerivation rec {
  name = "compute-api-openapi.json";
  src = scl-debug;
  dontUnpack = true;
  buildPhase = ''${scl-debug}/bin/compute-api-oas-exporter --out-file ./openapi.json'';
  installPhase = ''cp openapi.json $out'';
}
