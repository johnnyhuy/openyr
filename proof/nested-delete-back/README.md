# Returning from Delete to the in-match Load list

The baseline retail EB1 handler returns to Pause after Back from nested
Delete. That recording ends at the expected failing assertion. The fixed
handler returns to Load and shows a checkpoint added while Delete was open.
Its complete encoded match and protected checkpoint stay byte-identical
through right-click, confirmed deletion of the other checkpoint, Escape
and direct Pause to Delete navigation.

Set `OPENYR_GAMEDIR` to the retail installation and run this command to
regenerate the fixed shared-compositor frames.

```sh
OPENYR_DELETE_PROOF=.tmp/delete-fixed cargo test -p yr-app --bin openyr --locked delete_save -- --nocapture
```

For the live check, put the Python script and Xorg configuration in `.tmp/`
and copy `03-baseline-back-to-pause.png` to
`.tmp/delete-baseline/14-back-from-nested-delete.png`. Run the two commands
from a clean checkout of the tested source.

```sh
CARGO_BUILD_JOBS=2 python3 scripts/proof_build.py build --output .tmp/runtime-569-verified
python3 .tmp/check-delete-origin-live.py
```

The script creates disposable saves in the proof output directory. The
receipt links the captures to their source tree and records the original
checkpoint hash, title and row comparisons, and screenshot sizes and hashes.

The baseline and fixed handler recordings precede the update to an older
catalog test that expected nested Delete to return to Pause. The final live
receipt verifies the exact tree with that test updated.
