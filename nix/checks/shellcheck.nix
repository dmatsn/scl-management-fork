# SPDX-License-Identifier: EUPL-1.2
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
