# Animation clock cleanup

`yr-app::animation::UnitAnimations` observes movement and shot counters once per
completed simulation tick. These presentation clocks live outside `Sim` and its
save bytes. Their frame-selection policy remains documented in
`docs/formats/shp.md`; this change does not calibrate original playback.

Before #415, cleanup checked every retained ID with a fresh linear scan of the
live unit slice. Even with no deaths, N living units caused N(N+1)/2 ID checks
per update. This work grew quadratically before the ordinary BTreeMap lookups.

Each observed clock now records its last sampled tick. After sampling all live
units, one map traversal removes clocks whose mark differs from that tick.
Cleanup is O(retained clocks), and the whole update remains O(N log N) because
of the existing BTreeMap lookups. There is one additional u64 per clock, no
second membership collection, and no simulation or save-format field. Repeated
calls at the same tick return before sampling or cleanup, as before.

The army-churn regression removes and replaces 64 of 256 units for eight ticks.
It checks survivor movement and stationary phases, new IDs, removed clocks,
empty-army cleanup, repeat sampling and complete unchanged simulation save
bytes. Existing firing tests retain restart and expiry coverage.

Run the optional optimized probe with:

```sh
cargo test -p yr-app --release --lib animation_clock_scaling_probe -- --ignored --nocapture
```

It times only `UnitAnimations::update` over 48 distinct ticks for 512, 2048 and
8192 stationary unarmed units. Setup and simulation stepping are outside the
timed region. Timings describe this bookkeeping workload on the test machine,
not whole-frame throughput or a maximum supported army size. There is no timing
threshold in CI. The PR proof retains before/after terminal output, verification
commands, source hashes and an EB1 shared-compositor playback check.

## Shared building presentation sampling

Before #428, every building marker rescanned the building list for its owner's
power totals and first production host. N buildings therefore performed at
least N squared power contributions per redraw, even while idle.
`BuildingAnimations` now samples power and the first host of each role once
per redraw. Marker lookups search at most six roles in one owner's summary.
The owner key is a u8, bounding the owner map to 256 entries. Refinery unloading
still uses the simulation's authoritative docking query, once per owner with
a refinery. That query's internal scans are unchanged; this is not a claim
that all simulation or refinery work is linear.

Each redraw builds a fresh summary, including paused redraws. No cached tick,
new simulation field or save-format change can hide host destruction, health
changes, power shortages or completed production. The existing single-building
query remains available as an independent regression oracle. Authored checks
compare every animation field across all roles, duplicate hosts, four owners,
credit stalls, READY production, host destruction, empty bases and save/load.
The retail refinery test compares both paths throughout actual unloading.

Run the optional bookkeeping probe with:

```sh
cargo test -p yr-app --release --lib building_animation_scaling_probe -- --ignored --nocapture
```

It compares independent queries with shared sampling and all marker lookups
for 512, 2048 and 8192 idle buildings over eight redraws. Setup and simulation
stepping are outside the measurement. Timings are machine-specific and do not
measure complete rendering or establish original-game animation parity.

## Camera pan frame sampling (#1342)

The `battlefield_frame_pacing` benchmark in `frame_pacing.rs` steps the retail
XMP29U2 skirmish through fixed, horizontal, follow, wheel, keyboard, zoom-out
and diagonal camera stages. Five wall-clock-only release runs on the same
machine recorded 4,800 samples. Every stage stayed under 17 ms except one
first-frame draw per run, which took 26 to 28 ms before any pan stage. Pan
stage draws peaked at about 3 ms.

The 159 ms and 131 ms outliers in #1341 did not reproduce in the benchmark.
The benchmark now prints paired wall and calling-thread CPU durations on
Linux and macOS. Join `PACING <stage> <frame> <simulation_us> <draw_us>`
and `PACING_CPU <stage> <frame> <simulation_us> <draw_us>` by stage and frame.
Simulation timing includes animation presentation state updates. CPU
sampling uses `CLOCK_THREAD_CPUTIME_ID`, with `unavailable` for any interval
whose clock could not be read or is unsupported. Position capture, frame
hashing and log output happen after both timings.

The authored `frame_pacing_reports_wall_and_thread_cpu` check exercises the
same sampler on a stationary frame and a diagonal pan. A deliberate sleep
checks that the two clocks distinguish waiting from on-thread work. Wall
time can include preemption and waits. Thread CPU time counts work on the
sampling thread.

## Camera zoom transitions (#1386)

With `OPENYR_GAMEDIR` set to the retail directory, run the following on
each build. Alternate which build goes first across five pairs.

```sh
cargo test --locked --release -p yr-app --bin openyr -- battlefield_frame_pacing --ignored --nocapture
```

Sum simulation and draw times per frame. Frame zero of the wheel, keyboard,
zoom-out and diagonal stages changes the scale. Compare these four frames
separately from the remaining scrolling frames. Compare every `PIXEL` line
to check the frame hash and unit pose, including warm-up and fixed frames.

At 1280 x 800, changing scale used to redraw all 1,024,000 terrain pixels.
Matching map samples across scales reduced the median number needing fresh
shading to 178,103 in a separate instrumented run. In five paired release
runs against d0066e68, median elapsed time across 20 transitions fell from
10.70 to 5.68 ms. The number above 8.33 ms fell from 15 to two. All 4,800
frame hashes and poses matched. Median steady scrolling stayed near 3.70 ms.

In two seven-second Metal window runs at 100 Hz, each with 22 zoom changes
after warm-up, median draw time during zoom changes fell from 10.72 to
6.39 ms. Both builds presented at about 100 fps. The updated build had one
two-refresh interval during steady scrolling. These timings describe one
machine and do not set a CI threshold.

The longest steady pan in the paired runs took 38.16 ms elapsed and 4.00 ms
on the calling thread. That gap alone cannot distinguish scheduling delays
from waits. Neither earlier outlier above 130 ms recurred. Their cause
remains open in #1342.
