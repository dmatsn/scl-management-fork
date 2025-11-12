# SPDX-License-Identifier: GPL-2.0-only
{ lib
, stdenv
, fetchurl
}:

stdenv.mkDerivation rec {
  pname = "cloud-hypervisor-rust-fw";
  version = "0.5.0";

  # TODO build from rust source instead using prebuild file.
  src = fetchurl {
    url = "https://github.com/cloud-hypervisor/rust-hypervisor-firmware/releases/download/${version}/hypervisor-fw";
    sha256 = "sha256-Sgoel3No9rFdIZiiFr3t+aNQv15a4H4p5pU3PsFq2Vg=";
  };

  dontUnpack = true;

  installPhase = ''
    mkdir -p $out/
    cp ${src} $out/hypervisor-fw
  '';

  meta = with lib; {
    description = "Rust firmware for the cloud-hypervisor";
    homepage = "https://github.com/cloud-hypervisor/rust-hypervisor-firmware";
    changelog = "https://github.com/cloud-hypervisor/rust-hypervisor-firmware/releases/tag/${version}";
    license = licenses.asl20;
    maintainers = [ ];
    platforms = platforms.unix;
  };
}

