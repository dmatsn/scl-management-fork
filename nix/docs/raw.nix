# SPDX-License-Identifier: GPL-2.0-only
{ callPackage
, lib
, openapi-specs
, scl-mgmt-docs
, stdenv
, tf-provider-docs
}:

let
  module-docs = callPackage ./document-scl-modules.nix { };
in

stdenv.mkDerivation {
  name = "scl-management-documentation";
  passthru.sevenDocsName = "SCL-Management";

  src = lib.sourceByRegex ../../. [
    "^docs.*"
  ];

  buildPhase = ''
    # References: sclctl.
    cp ${../../cli/README.md} docs/references/sclctl.md

    # References: TF provider docs.
    mkdir -p docs/references/SCL_Terraform_Provider
    cp -R ${tf-provider-docs}/* docs/references/SCL_Terraform_Provider/

    # References: Rust docs.
    mkdir -p docs/references/rust_api
    cp -R ${scl-mgmt-docs}/share/doc/* docs/references/rust_api

    # References: OpenAPI.
    cp -R ${openapi-specs.scl-api} docs/references/internal-openapi.json
    cp -R ${openapi-specs.im-api} docs/references/external-openapi.json
    cp -R ${openapi-specs.compute-api} docs/references/compute-openapi.json
    cp -R ${openapi-specs.l2-net-api} docs/references/node-l2-net-openapi.json

    # References: Modules.
    mkdir -p docs/references
    cp -R ${module-docs} docs/references/modules

    # Remove irrelevant files.
    rm docs/img/README.md
  '';

  installPhase = ''
    cp -a docs $out
  '';
}
