# SPDX-License-Identifier: GPL-2.0-only
{ runCommand, bash, shellcheck, sclSrc }:
runCommand "shellcheck"
{
  nativeBuildInputs = [
    bash
    shellcheck
  ];
} ''
  for script in $(find ${sclSrc} -name "*.sh"); do
     echo "Checking: $script"
     shellcheck "$script"
  done

  touch $out
''
