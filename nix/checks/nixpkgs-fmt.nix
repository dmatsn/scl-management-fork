# SPDX-License-Identifier: EUPL-1.2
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
