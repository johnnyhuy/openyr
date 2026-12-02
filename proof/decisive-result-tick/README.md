# Match result timing

The targeted EB1 test eliminates each side with existing scenario commands.
It compares the exact result snapshots to a reference that advances through
the decisive tick and drains events as the application does. The baseline
recording shows tick 11 when the reference stops at tick 4. After the fix,
both outcomes stop at tick 4. Ordinary catch-up, elapsed time on the result
page and disk-restored results are also checked. The shared-compositor frames
were captured at tick 4.

The live frames show both completed saves opening in an actual Linux Xorg
window. The frames remain identical after one second, the application emits no
tick update, and both input saves retain their original bytes. The headless
recording shows explicit runs from tick 4 to tick 12 with both outcomes kept.
The generated save fixtures remain local.

Run these commands from the tested source tree with retail data configured.

```sh
export OPENYR_GAMEDIR=/workspace/game-data/RA2
export OPENYR_MENU_PROOF="$PWD/.tmp/frames"
export OPENYR_RESULT_FIXTURE_DIR="$PWD/.tmp/terminal-fixtures"
script -qec 'cargo test -p yr-app --bin openyr --locked retail_result_stops_the_window_clock_on_the_decisive_tick -- --nocapture' .tmp/focused.typescript
python3 scripts/proof_build.py build --output .tmp/runtime-553-verified
cp /path/to/proof/headless-result-check.sh /path/to/proof/check-result-live.py /path/to/proof/result-xorg.conf .tmp/
script -qec 'bash .tmp/headless-result-check.sh' .tmp/headless.typescript
script -qec 'python3 .tmp/check-result-live.py' .tmp/live.typescript
```

The Xorg application and capture run in one Linux task session with local
socket access. The proof does not measure original-game behavior or physical
macOS display or audio output.
