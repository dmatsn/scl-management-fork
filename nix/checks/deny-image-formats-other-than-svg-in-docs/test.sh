#!/usr/bin/env bash

if [ $# -ne 1 ]; then
  echo "Missing positional argument FILES"
  echo ""
  echo "Usage: $0 FILES"
  exit 1
fi

rg -t md --ignore-case '!\[.*\]\(\.+.*\.(png|jpeg|jpg|gif)\)' "$1"
RESULT=$?

if [ $RESULT -eq 0 ]; then
  echo "Error: Found linked images in non-SVG format!"
  exit 1
fi
if [ $RESULT -eq 2 ]; then
  exit 2
fi

echo "Check succeeded"
exit 0
