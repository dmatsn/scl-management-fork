# SPDX-License-Identifier: GPL-2.0-only
# Provides a python based HTTP server serving local files
# as well as a cirros RAW VM image. Attempts to listen on
# port 9999.

{ pkgs, fetchurl }:

pkgs.stdenv.mkDerivation rec {
  name = "vm-image-registry";
  nativeBuildInputs = [
    pkgs.makeWrapper
    pkgs.python3
    pkgs.qemu-utils
  ];

  sourceRoot = ".";
  srcs = [
    (fetchurl {
      url = "https://cloud-images.ubuntu.com/releases/22.04/release-20231211/ubuntu-22.04-server-cloudimg-amd64.img";
      sha256 = "sha256-bWrxfyjIldh+KQknJTcDh8Xhnv5X5YuW3FdP7tQkX4k=";
    })
  ];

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
