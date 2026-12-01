#!/usr/bin/env bash
set -euo pipefail
missing="$PWD/.tmp/nonexistent-retail-install"
test ! -e "$missing"
for filter in retail_team_keys retail_left_orders retail_tactical_orders; do
  status=0
  OPENYR_GAMEDIR="$missing" cargo test -p yr-app --bin openyr --locked "$filter" -- --nocapture > ".tmp/$filter-invalid.log" 2>&1 || status=$?
  test "$status" -eq 101
  rg -F "OPENYR_GAMEDIR is not a directory: $missing" ".tmp/$filter-invalid.log"
  printf '%s rejected the explicit path with exit %s.\n' "$filter" "$status"
done
test ! -d "$HOME/Games/RA2YR/prefix/drive_c/Westwood/RA2"
env -u OPENYR_GAMEDIR bash .tmp/tactical-checks.sh .tmp/without-retail-proof
test ! -e .tmp/without-retail-proof
printf 'All three tests allow the optional absent home install when OPENYR_GAMEDIR is unset.\n'
