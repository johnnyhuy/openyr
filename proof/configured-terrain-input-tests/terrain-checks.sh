#!/usr/bin/env bash
set -euo pipefail
export OPENYR_TERRAIN_DUMP="$PWD/$1/boundary"
export OPENYR_CAMERA_PROOF="$PWD/$1/camera"
for filter in retail_sparse_boundary_cursor_proof retail_elevated_camera_uses_the_drawn_anchor; do
  cargo test -p yr-app --bin openyr --locked "$filter" -- --nocapture
done
if test -d "$1"; then
  find "$1" -maxdepth 2 -type f | sort
else
  printf 'No proof files were produced.\n'
fi
