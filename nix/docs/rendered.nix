# SPDX-License-Identifier: GPL-2.0-only
{ lib
, stdenv
, python3
, python3Packages
, raw-docs
}:

stdenv.mkDerivation {
  name = "scl-management-documentation-rendered";

  src = lib.sourceByRegex ../../. [
    "mkdocs\.yaml"
  ];

  nativeBuildInputs = [
    python3
  ] ++ (with python3Packages; [
    mkdocs
    mkdocs-material
    mkdocs-swagger-ui-tag
  ]);

  shellHook = ''
    serve-docs() {
      mkdocs serve
    }
  '';

  buildPhase = ''
    cp -R ${raw-docs} docs
    mkdocs build --strict
  '';

  installPhase = ''
    cp -a site/ $out/
  '';
}
