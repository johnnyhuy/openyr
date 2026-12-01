#!/usr/bin/env bash
set -euo pipefail
export OPENYR_CURSOR_PROOF="$PWD/$1/cursor"
export OPENYR_GROUP_PROOF="$PWD/$1/groups"
export OPENYR_ORDER_PROOF="$PWD/$1/orders"
for filter in retail_team_keys retail_left_orders retail_tactical_orders; do
  cargo test -p yr-app --bin openyr --locked "$filter" -- --nocapture
done
if test -d "$1"; then
  find "$1" -maxdepth 2 -type f | sort
else
  printf 'No proof files were produced.\n'
fi
