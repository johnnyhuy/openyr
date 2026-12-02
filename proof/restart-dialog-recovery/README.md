# Restart recovery

The baseline recording shows Restart cancellation leaving Won for Pause.
The fixed retail EB1 handler run covers Won, Lost and Abort. Each case starts
the actual worker, cancels before polling its result, then drains it. A second
request fails with an unavailable directory. The error dismisses back to the
originating page. All three cases keep exact match and file bytes. The shared
frames include loading, cancellation and failure at tick 1.

The live Xorg run uses two completed retail EB1 saves at tick 4. XTest starts
Restart after the script temporarily renames a private link to the install.
The script captures the diagnostic, sends Escape and checks the returned
pixels against the original result. Both input saves retain their bytes.
The supplied install and generated saves stay outside the proof bundle.

Run from the tested source tree within one Linux task session. The isolated
Xorg window and the capture need local socket access.

```sh
export OPENYR_GAMEDIR=/workspace/game-data/RA2
export OPENYR_MENU_PROOF="$PWD/.tmp/frames"
script -qec 'cargo test -p yr-app --bin openyr --locked retail_cancelled_or_failed_restart_returns_to_its_match_dialog -- --nocapture' .tmp/focused.typescript
OPENYR_RESULT_FIXTURE_DIR="$PWD/.tmp/terminal-fixtures" cargo test -p yr-app --bin openyr --locked retail_result_stops_the_window_clock_on_the_decisive_tick
python3 scripts/proof_build.py build --output .tmp/runtime-557
cp /path/to/proof/check-restart-live.py /path/to/proof/restart-xorg.conf .tmp/
script -qec 'python3 .tmp/check-restart-live.py' .tmp/live.typescript
```
