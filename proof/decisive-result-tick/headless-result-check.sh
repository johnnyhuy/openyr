#!/usr/bin/env bash
set -euo pipefail
for result in won lost; do
    fixture=".tmp/terminal-fixtures/$result.oyrsave"
    original=$(sha256sum "$fixture")
    output=$(python3 scripts/proof_build.py run --receipt .tmp/runtime-553-verified/receipt.json -- \
        "$OPENYR_GAMEDIR" EB1.MMX --load "$fixture" --ticks 12 --passive)
    printf '%s\n' "$output"
    grep -q 'at tick 4' <<< "$output"
    grep -q "headless tick 12, hash .* ${result^}" <<< "$output"
    test "$(sha256sum "$fixture")" = "$original"
done
