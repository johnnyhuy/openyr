# Recovery after accepting F9

The baseline recording shows a cancelled F9 load opening Pause. The fixed
retail EB1 test cancels an accepted load at tick 2, immediately queues a new
F9 load to a missing path, drains both jobs and dismisses the diagnostic.
It compares complete match and file bytes and checks the selection and
queued order. The next clock advance reaches tick 3. Named Load cancel
returns to Pause. The shared compositor captures the loading and error
screens at tick 2.

The live Linux run creates a tick 1 EB1 save and opens it. It temporarily
renames only the test save, confirms F9, captures the error and uses Escape
to resume ticking. The proof records the paused and resumed title ticks
and the unchanged save SHA256. The save and retail archives remain local.

Run on the tested tree with Xorg and the native application in one Linux task.
Local socket access is required.

```sh
export OPENYR_GAMEDIR=/workspace/game-data/RA2
export OPENYR_MENU_PROOF="$PWD/.tmp/frames"
script -qec 'cargo test -p yr-app --bin openyr --locked retail_cancelled_or_failed_f9_load_resumes_the_running_match -- --nocapture' .tmp/focused.typescript
python3 scripts/proof_build.py build --output .tmp/runtime-561
cp /path/to/proof/check-f9-recovery-live.py /path/to/proof/quickload-recovery-xorg.conf .tmp/
script -qec 'python3 .tmp/check-f9-recovery-live.py' .tmp/live.typescript
```
