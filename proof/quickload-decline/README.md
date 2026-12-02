# F9 quick-load dismissal

The baseline terminal recording shows Escape from F9 entering Load. The fixed
retail EB1 handler test checks Escape, No and right-click. Each route returns
to the world with the same selected unit, queued order, and exact match and
file bytes. A subsequent clock advance steps once. A fresh F9 accept restores
the tick 1 save, and a named Load decline returns to its selected row. The
shared compositor shows the confirmation and its captured filename at tick 1.

The Xorg run uses actual keyboard and mouse events in the running OpenYR
window. It records a paused title tick on each F9 confirmation and a later
tick after its dismissal. The saved file keeps its SHA256. The save and
retail archives remain local.

Run from a clean tested source tree. Start Xorg, the window, and capture in
the same Linux task session with local socket access.

```sh
export OPENYR_GAMEDIR=/workspace/game-data/RA2
export OPENYR_MENU_PROOF="$PWD/.tmp/frames"
script -qec 'cargo test -p yr-app --bin openyr --locked retail_declining_f9_returns_to_the_match_and_preserves_input_state -- --nocapture' .tmp/focused.typescript
python3 scripts/proof_build.py build --output .tmp/runtime-559
cp /path/to/proof/check-quickload-live.py /path/to/proof/quickload-xorg.conf .tmp/
script -qec 'python3 .tmp/check-quickload-live.py' .tmp/live.typescript
```
