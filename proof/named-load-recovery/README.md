# Named Load recovery in retail EB1

The baseline handler goes to Pause after the diagnostic. That recording ends
at the expected failing assertion. The fixed handler returns to the selected
Load row after a diagnostic or cancellation, holds the active match and queued
order, and restores the exact checkpoint on a valid retry.

With `OPENYR_GAMEDIR` set to the retail install, regenerate the fixed
compositor references using the tested source.

```sh
OPENYR_MENU_PROOF=.tmp/named-fixed-verified cargo test -p yr-app --bin openyr --locked named_load_ -- --nocapture
```

To repeat the live check, copy the Python script and Xorg configuration to
`.tmp/`. Copy the baseline frame to
`.tmp/named-baseline/named-load-after-error.png` and use a clean checkout.

```sh
CARGO_BUILD_JOBS=2 python3 scripts/proof_build.py build --output .tmp/runtime-574-verified
python3 .tmp/check-named-load-live.py
```

The script creates disposable checkpoints. The live receipt records the
verified tree, screenshots, pixels, frozen tick and restored hash.
