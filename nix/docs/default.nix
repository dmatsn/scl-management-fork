# SPDX-License-Identifier: GPL-2.0-only
{ callPackage, scl-mgmt, scl-tf-provider }:

rec {

  scl-rustdoc = scl-mgmt.docs;

  tf-provider = callPackage ./tf-provider { inherit scl-tf-provider; };

  openapi = callPackage ../openapi { scl-debug = scl-mgmt.packages.scl-management-debug; };

  raw = callPackage ./raw.nix {
    openapi-specs = openapi;
    scl-mgmt-docs = scl-mgmt.docs;
    tf-provider-docs = callPackage ./tf-provider { inherit scl-tf-provider; };
  };

  rendered = callPackage ./rendered.nix { raw-docs = raw; };
}
