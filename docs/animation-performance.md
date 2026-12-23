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

Set `OPENYR_DRAW_STAGE_TIMING=1` for a diagnostic run. In addition to the
total timings, it emits four `PACING_DRAW <camera_stage> <frame> <draw_stage>
<wall_us> <thread_cpu_us>` rows per frame. The stages cover terrain and
visibility preparation, world objects and effects, applying shroud to
the framebuffer and hit map, then overlays, sidebar and cursor. Compare
the stage times with the total draw row for the same frame. A large wall
gap with little calling-thread CPU still needs a scheduler or wait trace.
Keep the probe off for baseline timings, since sampling adds clock reads.
The probe is compiled only into tests.

The authored `frame_pacing_reports_wall_and_thread_cpu` check exercises the
same sampler on a stationary frame and a diagonal pan. A deliberate sleep
checks that the two clocks distinguish waiting from on-thread work. Wall
time can include preemption and waits. Thread CPU time counts work on the
sampling thread.
The authored `pan_draw_probe_reports_stages_without_changing_frame_or_pick_pixels`
check compares probe-enabled and ordinary draws at a fixed camera position
and during a fractional diagonal pan. It checks all RGBA bytes, pick IDs
and simulation hashes and requires each visible-frame stage to be recorded.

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

## Fractional diagonal scrolling (#1445)

In a 1280 x 800 release run at 110% zoom, a horizontal pan reused each
cached row in one or two runs. A diagonal pan at the same speed needed
232 or 233 because the columns that repeated changed from frame to
frame. Copying each run separately meant hundreds of small copies for
both terrain and shroud on every row.

When the cached destination is contiguous and the average run is shorter
than 16 pixels, the renderer now builds one source column list for the
viewport. Every cached row uses that list for both colour and shroud.
Longer runs and rows with internal gaps keep the slice copies. Newly
exposed pixels still go through normal shading.

Repeat the paired benchmark above and compare frames 1 through 119 of
the diagonal stage separately. Frame zero includes a zoom change. Over
five pairs against a3e168bd on macOS, median elapsed time across the 595
diagonal frames fell from 5.41 to 4.16 ms. The 95th percentile fell from
5.71 to 4.48 ms. Median thread CPU fell from 5.40 to 4.16 ms. Horizontal
pans at the same zoom took 3.51 ms on both builds. All 4,800 frame hashes
and unit poses matched. Neither run set reproduced the earlier 159 ms
stall. This benchmark measures simulation and drawing before presentation.

In separate seven-second Metal window runs on a 100 Hz display, median
draw time after the first half second fell from 5.80 to 4.79 ms. The
earlier build presented 99.42 frames per second and the updated one
presented 99.57. Both missed some refreshes. One interval on the updated
build covered three refreshes. These runs measure one machine and do
not establish a frame rate guarantee.
