# SPDX-License-Identifier: GPL-2.0-only
{ lib
, stdenv
, fetchurl
}:

stdenv.mkDerivation rec {
  pname = "cloud-hypervisor";
  version = "v49.0";

  # TODO build from rust source instead using prebuild file.
  src = fetchurl {
    url = "https://github.com/cloud-hypervisor/cloud-hypervisor/releases/download/${version}/cloud-hypervisor-static";
    sha256 = "sha256-iZv60BE/3a5ECwO8ju5ugG3VGIlG0zzAbP316DciFnc=";
  };

  dontUnpack = true;

  installPhase = ''
    mkdir -p $out/bin
    cp ${src} $out/bin/cloud-hypervisor
    chmod +x $out/bin/cloud-hypervisor
  '';

  meta = with lib; {
    description = "Cloud Hypervisor is an open source Virtual Machine Monitor";
    homepage = "https://github.com/cloud-hypervisor/cloud-hypervisor";
    changelog = "https://github.com/cloud-hypervisor/cloud-hypervisor/releases/tag/${version}";
    license = licenses.asl20;
    maintainers = [ ];
    platforms = platforms.unix;
  };
}

