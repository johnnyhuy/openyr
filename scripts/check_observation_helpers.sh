#!/bin/sh
# Build only. Keep the user's Wine prefix out of the check.
set -eu
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
mkdir -p "$scratch/prefix/drive_c"
python3 tools/wine-oracle/oracle.py build --prefix "$scratch/prefix" --out "$scratch/build"
