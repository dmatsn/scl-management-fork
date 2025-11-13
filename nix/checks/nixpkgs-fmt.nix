# SPDX-License-Identifier: GPL-2.0-only
{ runCommand, bash, nixpkgs-fmt, sclSrc }:
runCommand "nixpkgs-fmt"
{
  nativeBuildInputs = [
    bash
    nixpkgs-fmt
  ];
} ''
  for script in $(find ${sclSrc} -name "*.nix"); do
     echo "Checking: $script"
     nixpkgs-fmt --check "$script"
  done

  touch $out
''
