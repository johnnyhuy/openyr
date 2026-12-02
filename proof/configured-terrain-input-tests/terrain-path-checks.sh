#!/usr/bin/env bash
set -euo pipefail
missing="$PWD/.tmp/nonexistent-retail-install"
test ! -e "$missing"
for filter in retail_sparse_boundary_cursor_proof retail_elevated_camera_uses_the_drawn_anchor; do
  status=0
  OPENYR_GAMEDIR="$missing" cargo test -p yr-app --bin openyr --locked "$filter" -- --nocapture > ".tmp/$filter-invalid.log" 2>&1 || status=$?
  test "$status" -eq 101
  rg -F "OPENYR_GAMEDIR is not a directory: $missing" ".tmp/$filter-invalid.log"
  printf '%s rejected the explicit path with exit %s.\n' "$filter" "$status"
done
test ! -d "$HOME/Games/RA2YR/prefix/drive_c/Westwood/RA2"
env -u OPENYR_GAMEDIR bash .tmp/terrain-checks.sh .tmp/without-retail-proof
test ! -e .tmp/without-retail-proof
printf 'Both tests allow the optional absent home install when OPENYR_GAMEDIR is unset.\n'
