# Save catalog isolation checks

The baseline check on `18c3f66` shows a storage diagnostic before the player
chooses a save action. The regression test exits with code 101 at that point.
The fixed check opens Pause and Main, exercises Controls and confirms the
storage error on actual save-list entry. After the folder is restored, the
list opens without a selection and the chosen row identifies the new path.

The live sequence loads a disposable EB1 checkpoint and temporarily replaces
its parent directory with a regular file. Load displays the catalog error.
Escape returns to Pause at the same tick, then a restored folder lets the
player retry and load the original checkpoint. The live receipt records the
source tree, screenshots, paused tick, fixture hash and restored match hash.

With `OPENYR_GAMEDIR` set to the retail install, run the tests on the fixed
source. Place the bundled Python and Xorg config in `.tmp/` to repeat the
live check from a clean checkout.

```sh
OPENYR_SAVE_IDENTITY_PROOF=.tmp/fixed cargo test -p yr-app --bin openyr --locked menu_flow::tests::save_identity -- --nocapture
CARGO_BUILD_JOBS=2 python3 scripts/proof_build.py build --output .tmp/runtime-578
python3 .tmp/check-save-catalog-live.py
```
