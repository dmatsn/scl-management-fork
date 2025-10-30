# SPDX-License-Identifier: GPL-2.0-only
# Checks if there are embedded images in markdown files with a local
# origin that use a different image format than SVG.

{ runCommand, bash, ripgrep, sclSrc }:

runCommand "deny-image-formats-other-than-svg-in-docs"
{
  nativeBuildInputs = [
    bash
    ripgrep
  ];
} ''
  bash ${./test.sh} ${sclSrc}
  touch $out
''
