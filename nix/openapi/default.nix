# SPDX-License-Identifier: GPL-2.0-only
# Provides OpenAPI specifications of various services of the SCL.
# Attributes directly point to JSON files of the respective sevice.

{ pkgs
, scl-debug # SCL binaries compilied with openapi features flag.
}:
rec {
  scl-api = pkgs.callPackage ./scl.nix { inherit scl-debug; };
  im-api = pkgs.callPackage ./ima.nix { openapi = scl-api; };
  compute-api = pkgs.callPackage ./compute-api.nix { inherit scl-debug; };
  l2-net-api = pkgs.callPackage ./node-l2-net-api.nix { inherit scl-debug; };
}
