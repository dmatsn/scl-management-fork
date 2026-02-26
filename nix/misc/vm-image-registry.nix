# SPDX-License-Identifier: EUPL-1.2
# Provides a python based HTTP server serving local files
# as well as a cirros RAW VM image. Attempts to listen on
# port 9999.

{ pkgs, fetchurl, lib, vmImages }:

pkgs.stdenv.mkDerivation {
  name = "vm-image-registry";
  nativeBuildInputs = [
    pkgs.makeWrapper
    pkgs.python3
    pkgs.qemu-utils
  ];

  sourceRoot = ".";
  srcs = lib.lists.forEach vmImages (vmImage: fetchurl { inherit (vmImage) url hash; });

  dontUnpack = true;

  buildPhase = ''
    for src in $srcs; do
      raw=$(echo $(stripHash $src) | sed 's/\.img$/.raw/g')
      ${pkgs.qemu-utils}/bin/qemu-img convert -p -f qcow2 -O raw "$src" "$raw"
    done
  '';

  installPhase = ''
    mkdir -p $out/share
    install -Dm644 ./*.raw "$out/share/"
    makeWrapper ${pkgs.python3}/bin/python3 $out/registry --add-flags "-m http.server -d $out/share 9999"
  '';
}
