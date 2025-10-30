# SPDX-License-Identifier: GPL-2.0-only
# Checks that *.drawio.svg files have an embedded drawio content.

{ runCommand, bash, sclSrc }:

runCommand "check-drawio-source"
{
  nativeBuildInputs = [
    bash
  ];
} ''
  echo "Checking that *.drawio.svg files contain drawio source data..."
  grep -EL 'content=.+app\.diagrams\.net' ${sclSrc}/docs/img/*.drawio.svg > offenders.txt

  # The -L option above (files without match) returns 0 regardless of whether any
  # files were found or not, so we need to interpret the result.
  if [ -s offenders.txt ]; then
    echo "Found the following offenders:"
    cat offenders.txt
    exit 1
  fi

  echo "Check succeeded"
  touch $out
''
