# SPDX-License-Identifier: GPL-2.0-only
{ runCommand, bash, go, sclSrc }:
runCommand "gofmt"
{
  nativeBuildInputs = [
    bash
    go
  ];
} ''
  for script in $(find ${sclSrc} -name "*.go"); do
     echo "Checking: $script"
     test -z $(gofmt -l "$script")
  done

  touch $out
''
