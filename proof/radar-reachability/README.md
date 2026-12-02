# Powered-radar reachability on retail Bering Strait

The source uses the battlefield movement check before accepting radar orders.
The fixture builds and powers AMRADR on retail `XMP26S6.MAP` with AI disabled,
then clicks radar pixel (1126, 77) in a 1280x800 frame. This targets cell center
(9.5, 126.5) at tick 696.

- The baseline recording ends with the expected regression assertion failure.
  One selected ground unit had no route, and the baseline still queued Move.
- The fixed recording shows zero orders with 10 selected units using both
  Move and Attack-move. The reachable-order case queues one owned unit with
  identical match bytes.
- The compositor frames show the baseline success text, the fixed blocked
  text and red destination, and the frame after the blocked notice expires.
- The Xorg frames show the live window responding to a plain radar click and
  Ctrl+Shift-click. The receipt's elapsed values include image capture and
  encoding. The shared compositor check covers expiry.

The fixture can be regenerated with
`OPENYR_RADAR_ORDER_PROOF=.tmp/bering-proof cargo test -p yr-app --bin openyr --locked retail_radar_rejects_unreachable_destinations_and_counts_reachable_units -- --nocapture`.
The installed game-data path is supplied through `OPENYR_GAMEDIR`.
The baseline and fixed recordings predate changes to the older synthetic
test fixtures. The final Xorg receipt verifies the exact source tree used
for the PR. The screenshots are derived from user-supplied retail data.

To repeat the live check, put the included Python file and Xorg configuration
in `.tmp/`. Copy `03-baseline-compositor.png` to
`.tmp/bering-baseline/1280x800-blocked-radar-visible.png` and regenerate the retail
fixture. From a clean checkout of the tested source, run
`CARGO_BUILD_JOBS=2 python3 scripts/proof_build.py build --output .tmp/runtime-563-verified`
and then `python3 .tmp/check-radar-reachability-live.py`.
