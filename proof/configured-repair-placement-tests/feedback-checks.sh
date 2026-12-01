#!/usr/bin/env bash
set -euo pipefail
export OPENYR_PLACEMENT_ORDER_PROOF="$PWD/$1/placement"
export OPENYR_SERVICE_ORDER_PROOF="$PWD/$1/service"
for filter in retail_placement_notices retail_service_notices; do
  cargo test -p yr-app --bin openyr --locked "$filter" -- --nocapture
done
if test -d "$1"; then
  find "$1" -maxdepth 2 -type f | sort
else
  printf 'No proof files were produced.\n'
fi
