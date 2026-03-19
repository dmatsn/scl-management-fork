# SPDX-License-Identifier: EUPL-1.2
{ lib
, stdenv
, fetchurl
}:

stdenv.mkDerivation rec {
  pname = "cloud-hypervisor";
  version = "v51.1";

  # TODO build from rust source instead using prebuild file.
  src = fetchurl {
    url = "https://github.com/cloud-hypervisor/cloud-hypervisor/releases/download/${version}/cloud-hypervisor-static";
    sha256 = "sha256-oVPa+ugLrpJUXEqRZXgkVLbAOVja5bEoyptun1ECOX0=";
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

