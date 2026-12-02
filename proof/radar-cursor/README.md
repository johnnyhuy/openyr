# Powered-radar cursor proof

The baseline on main uses the normal arrow at radar pixel (1126, 77). The
terminal recording ends at the expected regression assertion. The fixed
frames use Blocked there for all ten selected units and show Move or
Attack-move at (1216, 85). The captures use OpenYR and retail Bering Strait.

The retail fixture builds the Allied radar in normal production and waits
until it is active. Its initial tick and state hash are in
`retail-fixture.json`. Recreate it from the tested source with this command.

```sh
OPENYR_RADAR_CURSOR_PROOF=.tmp/cursor-fixed cargo test -p yr-app --bin openyr --locked retail_radar_ -- --nocapture
```

For live verification, copy the included script and Xorg configuration to
`.tmp/`, build and run the following commands in one shell session, and
provide the retail install through `OPENYR_GAMEDIR`.

```sh
CARGO_BUILD_JOBS=2 python3 scripts/proof_build.py build --output .tmp/runtime-565
python3 .tmp/check-radar-cursor-live.py
```

The Xorg receipt includes the verified source tree and screenshot hashes.
It checks the exact red and green mask of the static blocked cursor, and
checks the colors of the animated Move and Attack-move families.
