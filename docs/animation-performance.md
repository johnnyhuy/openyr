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
Each `PICK` line hashes the full object ID buffer after drawing. Compare
these lines too, including frames on which the camera changes direction.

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
Longer runs keep the slice copies. The next section covers internal gaps.
Newly exposed pixels still go through normal shading.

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

## Scrolling below 100% zoom (#1548)

After two keyboard zoom-out steps, moving 2.34375 screen pixels from map
position 10 split the first 1,280-pixel row into 647 cached runs and 564
missing columns. Copying each short run once for colour and once for
shroud repeats that cost for every cached row. The renderer now pairs
each cached destination column with its source once per view. It leaves
gaps untouched so freshly sampled ground starts with the clear shroud
level. The same rule for choosing short runs applies at every zoom.

Set `OPENYR_GAMEDIR` and run both schedules on each build with stage
timing off. For a comparison against bebd5f08, use the same test files
and test-only object ID accessor on both builds.

```sh
export CARGO_PROFILE_RELEASE_LTO=off
cargo test --locked --release -p yr-app --bin openyr -- zoomed_out_pan_frame_pacing --ignored --nocapture
cargo test --locked --release -p yr-app --bin openyr -- battlefield_frame_pacing --ignored --nocapture
```

The extra schedule runs 120 frames per stage on XMP29U2 at 1280 x 800.
It pans diagonally by five screen pixels after one wheel step, after one
and two keyboard steps, and at half zoom. It then tests horizontal
tracking at both keyboard scales.
The camera reverses at frames 40 and 80. Each frame advances one simulation
tick. The timings cover simulation and drawing before presentation.

In five alternating pairs on arm64 macOS, median elapsed time across all
3,600 zoomed-out scrolling frames fell from 7.93 to 5.92 ms. The 95th
percentile fell from 10.399 to 7.215 ms. Median thread CPU fell from 7.80 to
5.87 ms. The count above 8.33 ms fell from 1,170 to 88. At half zoom the
median stayed close to 5.95 ms. Some pans at that scale have no matching
columns to reuse.

The existing camera schedule held at a 3.68 ms median across 3,600
scrolling frames per build. Across both schedules all 9,600 pairs matched
for frame and hit ID hashes, unit position and facing. The authored
scene also compares every colour, shroud level and hit ID against a
fresh draw on both sides of a reversal.

The slowest updated frame still took 82.34 ms elapsed with 7.17 ms of
thread CPU. A separate macOS System Trace run peaked at 16.15 ms with
6.08 ms of thread CPU on tracking frame 49 after one zoom-out step.
The scheduler preempted the thread 27 times for 10.07 ms in that frame.
The trace cannot explain the untraced 82 ms frame or the earlier 159 ms
stall (#1342). These timings do not establish a display frame rate.

## Scouting across a shroud boundary (#1692)

On 12f678da, the first change of sight at frame 39 of the scouting
route discarded all 1,024,000 samples in the viewport. A tile's shade
or its neighbour's boundary can change without the rest of the map
changing. Track the extent of each ground and scenery slot as the map
is drawn, including pixels above raised tiles and overhanging trees.
On each affected row, refresh the interval between the first and last
changed sample together with columns exposed by the pan. Clear old
shroud and partial edge colours there before sampling again.

Set `OPENYR_GAMEDIR` and run the scouting test on both builds. For
12f678da use the same `frame_pacing.rs` and the test-only
`TerrainFrame::resampled` counter. Reset it on entry to `draw` and
add the length of each row's redraw list.

```sh
export CARGO_PROFILE_RELEASE_LTO=off OPENYR_DRAW_STAGE_TIMING=1
cargo test --locked --release -p yr-app --bin openyr -- scouting_frame_pacing --ignored --nocapture
```

Both 360-frame runs use XMP29U2 at 1280 x 800 with one tick per draw.
The vehicle heads 14 cells along each axis and gets a return order at
frame 180. The first camera stays still. The second pans 3.5 screen
pixels on each axis at 110% zoom and reverses every 40 frames.

Five paired runs on arm64 macOS alternated which build ran first.
The comparison uses the same 14 frames per camera where the old build
sampled the whole viewport after frame zero.
Across these 140 pairs, median terrain samples fell from 1,024,000 to
8,176. The maximum after the change was 27,851.

| Elapsed time for simulation and drawing | 12f678da | With reuse |
| --- | ---: | ---: |
| Median, fixed camera | 9.12 ms | 3.26 ms |
| Median, panning | 10.14 ms | 4.08 ms |
| 95th percentile, both cameras | 13.29 ms | 7.24 ms |
| Frames over 8.33 ms | 140 | 0 |

The renderer checks translated edge colours for stale pixels only
when sight changes. Across the 3,450 other frames after warm-up,
median simulation and draw time rose from 3.06 to 3.28 ms. Median CPU
time in the object stage rose by 0.16 ms (#1693). Across all 3,600
frames, including initial views, the count above 8.33 ms fell from
150 to 11.

Frame and hit ID hashes, vehicle position and facing matched across
all 3,600 pairs and the 1,920 pairs from both camera schedules above.
The authored test also compares every colour, shroud level and hit ID
to a fresh draw. These measurements exclude display presentation.
The separate long stalls in #1342 remain unexplained.

## Reusing sprite columns (#1693)

The object timing difference in #1692 depended on the build. On arm64
macOS with Rust 1.101.0, the 12f678da test binary copied an opaque
pixel directly. The c6b7237d test binary (same tree as fbb20e5a)
called a slice copy helper for each opaque pixel. These builds
disabled LTO. Both standalone executables built with LTO off used
the helper. Both instrumented app builds with the default ThinLTO
copied directly.

Run the scouting command above on both revisions and group the
`PACING_DRAW` lines by camera and frame. Compare the 3,450 frames
outside the ten initial views and 140 full refreshes identified on
12f678da. The app probes ran the same route with timers around shadow
allocation, marker preparation, ground layers, shadows, clearing hit
IDs and painting bodies. Sum those six thread CPU times per frame
before taking the median. The timers and route were local to the probe.
The baseline for the following comparisons is fbb20e5a.

| Median object CPU time | Before | After |
| --- | ---: | ---: |
| Release test with LTO off | 0.976 ms | 0.674 ms |
| Release app probe with ThinLTO | 0.776 ms | 0.617 ms |

For comparison the 12f678da app probe took 0.775 ms. The earlier
test difference did not carry over to the two app probes. In both
build configurations, each sprite pass now computes the clipped
horizontal samples once and uses the same indices on every row.
One short-lived vector stores up to one pair of column indices per
visible screen column. Colour, hit IDs and shadows use pixel offsets
and an opaque copy assigns one RGBA array.

The authored 20 by 30 draw made 601 horizontal samples before the
change, including a check for an empty span. It now makes 20. Across
five alternating pairs, all 3,600 scouting frames and 1,920 further
camera frames matched for colour and hit ID hashes, position and
facing. On 140 reveal frames the app probe's median simulation and
draw time fell from 3.147 to 2.872 ms. One updated frame exceeded
8.33 ms. The next section covers the extra terrain CPU time
during ordinary fractional pans (#1695). These headless measurements exclude
presentation and cannot explain the live stalls in #1342.

## Sharing terrain and shroud lookups (#1695)

On the scouting route above, the ThinLTO app probe spent a median
1.332 ms of thread CPU on terrain at 12f678da and 1.548 ms at
fbb20e5a between changes of sight. All 345 ordinary pan frames
had a higher median across five runs. In both directions, the camera
exposed three or four rows and columns per step. Sample counts
were unchanged.

The 110% pan uses a column index for each cached pixel. The old
renderer read that index separately for colour and for the shroud.
In the arm64 ThinLTO probes, the inlined loops also reloaded values
from the stack on each iteration. Disabling stage timing still left
those loads in the draw. The standalone builds with LTO off did
not show the same instruction change.

As a control, keeping the two copies separate but moving them out
of the draw function reduced median terrain CPU from 1.666 to
1.420 ms. With no stage timers, median CPU for the whole draw fell
from 3.065 to 2.764 ms in that experiment. The renderer now uses a
single lookup for both layers, including rows with uncached gaps.
Long contiguous runs still use bulk copies. When sight changes,
the renderer clears the old mask before shading new terrain.

Run the same scouting test with the release settings above. For the
app comparison, use the same route in a local release build with
default ThinLTO. Time the production `draw_frame` call from outside,
then repeat with the stage timers described in #1693. Alternate
which binary runs first. Join by camera and frame index. Exclude
frame zero and the 14 original full refreshes from each pan.

| Median CPU across 1,725 ordinary pan frames | 09358fbc | Shared lookup |
| --- | ---: | ---: |
| Whole draw without stage timers, ThinLTO | 3.169 ms | 2.666 ms |
| Terrain with stage timers, ThinLTO | 1.643 ms | 1.214 ms |
| Terrain in the release test, LTO off | 1.466 ms | 1.227 ms |

On 70 panning frames where sight changed, median terrain CPU in the
app probe went from 1.7985 to 1.363 ms. The release tests matched
on colour and hit ID hashes, position, facing and terrain sample
counts across 3,600 scouting pairs and 1,920 more camera pairs.
The authored fixture checks all colour bytes, shroud levels and hit
IDs against uncached draws for 109 frames. Disabling stale fade
removal in a scratch build produced a colour mismatch at frame 100.

With stage timers off, median draw CPU for a stationary camera
stayed at 1.609 ms. During ordinary pans, the 95th percentile of
elapsed simulation and draw time rose from 6.823 to 7.162 ms.
Both builds exceeded 8.33 ms on 57 of those frames. These timings
exclude display presentation. The stalls in #1342 remain open.

## A long pan under System Trace (#1342)

On 865f6403 the zoomed-out benchmark above recorded a 168.536 ms frame
at `diag-wheel 52`. The calling thread used 7.174 ms of CPU. macOS recorded
102 preemptions totalling 161.363 ms and no blocked interval in that frame.
Terrain accounted for 157.681 ms of that preempted time. The same input
took 8.424 ms without tracing. All 960 frames matched for pixels, hit IDs
and unit poses.

With `OPENYR_DRAW_STAGE_TIMING=1`, match the test thread's output writes
to the frame log by order and byte count. The seven thread CPU clock calls
before each report bracket simulation, drawing and the four draw stages.
Clip scheduler intervals at those calls to exclude hashing and logging.

A gap in syscall records left 96 frames without complete boundaries.
The other 864 frames included all 16 pans over 16.67 ms. Their full frame
times agreed with the trace boundaries within 2.13 microseconds. Recording
can change scheduling. This [trace](https://github.com/johnnyhuy/openyr/issues/1342#issuecomment-8094371157)
explains the new headless stall. It cannot establish the cause of earlier
untraced stalls or a missed refresh in a live window.

## Sidebar redraws during scrolling (#1553)

At 1280 x 800 the panel background alone covers 134,400 pixels. The canvas
used to check the bounds of each pixel and divide the image offset to
recover its row and column. It now clips each rectangle and image once.
Fills write whole row slices. Images advance by the original source width,
skip fully transparent pixels and copy all four channels for the rest.

I ran both schedules above in five alternating pairs against 865f6403.
Each row covers 3,600 scrolling frames per build. Times include simulation
and drawing in milliseconds, truncated to whole microseconds. They exclude
presentation.

| Camera schedule | Median elapsed | 95th percentile elapsed | Median thread CPU | 95th percentile CPU |
| --- | ---: | ---: | ---: | ---: |
| Standard, before | 3.617 | 4.617 | 3.593 | 4.423 |
| Standard, after | 2.758 | 5.095 | 2.730 | 3.672 |
| Zoomed out, before | 6.348 | 8.544 | 6.012 | 6.852 |
| Zoomed out, after | 5.429 | 7.614 | 5.094 | 5.905 |

All 9,600 pairs matched for pixel and hit ID hashes, positions and headings,
including warm-up and fixed frames. A separate instrumented horizontal pan
measured median overlay CPU time of 1.347 ms before and 0.430 ms after.
The standard schedule had a worse elapsed 95th percentile despite lower
CPU times. The slowest updated zoomed-out frame took 108.552 ms elapsed
with 5.979 ms of thread CPU. It had no scheduler trace.

## Live presentation gaps during a pan (#1342)

Two frames took more than 25 ms to appear after the preceding frame in a
[buffered Metal trace](https://github.com/johnnyhuy/openyr/issues/1342#issuecomment-8095744950).
Both had already been submitted when the gap began. Two submissions later,
the main thread waited on a semaphore inside `CAMetalLayer nextDrawable`.
That identifies the wait in OpenYR. The reason for the display delay is
still unknown.

| Display frame | Gap (ms) | Later submission | Elapsed (ms) | Thread CPU (ms) | Blocked (ms) |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 383 | 58.332 | 385 | 50.744 | 1.545 | 49.122 |
| 699 | 41.666 | 701 | 43.104 | 1.247 | 41.851 |

A local build of 44664f6e ran XMP29U2 with seed 42 and Very Fast at
1280 x 800, 120 Hz and zoom 1/1.1. A diagonal pan moved five pixels per
display step and reversed every 40 steps. A vehicle received alternating
orders every 60 ticks. Each run lasted 13 seconds. Measurements excluded
the first half second and ended at the last available presentation time.

An early probe blocked for about 49 ms writing a log line. I discarded that
run and buffered both CPU samples and Metal presentation times in memory.
I matched all 13,606 thread CPU readings to the return values of
`thread_selfusage` in order, converted to nanoseconds. For each stage,
I clipped the scheduler intervals to the bounding calls. The largest
difference between stage durations on the two clocks was 15 microseconds.

Drawing peaked at 8.904 ms across 1,462 traced frames and 8.791 ms across
1,491 untraced frames. The latter had a maximum display gap of 16.666 ms.
Positions and headings agreed at all 745 shared ticks. Tracing can affect
scheduling. The earlier 131 and 159 ms samples remain unexplained.

### Two or three drawables

Six further untraced runs used limits of 3, 2, 2, 3, 3 and 2 with vertical
sync enabled. At 120 Hz, 12.5 ms is one and a half refresh periods.

| Limit | Median from submission end to display | Gaps of at least 12.5 ms | Per run |
| ---: | ---: | ---: | ---: |
| 3 | 30.853 ms | 56 of 4,429 (1.26%) | 10, 23, 23 |
| 2 | 22.594 ms | 100 of 4,387 (2.28%) | 12, 24, 64 |

With two drawables, the median fell by about one refresh and long
gaps were more frequent. One run accounts for most of the difference.
Both limits peaked at 49.999 ms and the vehicle poses agreed at all 739
shared ticks. The default stays at three. These timings exclude the
input path.

### Replaying the missed redraws

The intervals between event loop wakes were 56.619 and 48.278 ms.
The test `delayed_redraws_keep_the_pan_pose_and_pick_map_in_step` moves
those wake schedules to a turn and a straight drive on an authored route.
It preserves the phase relative to the 60 Hz simulation tick and rounds
the delay from each scheduled step to the nearest microsecond.

| Scheduled steps in trace | Delay at each step (us) | Steps in test |
| --- | --- | --- |
| 399, 405, 407 | 688, 7308, 746 | 17, 23, 25 |
| 728, 733, 735 | 1122, 7733, 662 | 88, 93, 95 |

With a held right arrow the test compares the last draw before the gap
and the next two draws with a run that draws every step. A deliberate
one-step delay at step 23 changed the displayed heading from 202 to 200
at tick 13 without changing the simulation hash. Restoring the scheduled
step matched all six samples for camera position, vehicle pose, pixels,
pick IDs and simulation hash. This checks recovery after a missed redraw.
It cannot restore a frame the display missed.

### A 140 ms pause at 100 Hz

In a [live trace](https://github.com/johnnyhuy/openyr/issues/1342#issuecomment-8115291207)
frame 300 appeared 139.949 ms after frame 299. Its GPU work, including
the Present command, had finished 15.974 ms before frame 299 appeared.
The app's main thread spent 124.730 ms of the gap blocked and 0.054 ms
preempted. On submission 303 alone, acquiring a drawable took 120.598 ms.
All 21,067 thread CPU readings matched the trace in order. This locates
the wait in the app. Why the display held frame 300 remains open.

The jump came four frames later. Frames 303 and 304 appeared 9.996 ms
apart, but the scheduled sample advanced 13 steps. The centre of the
vehicle's clickable bounds moved 70 px. Three runs without tracing
showed the same steps separately, with 3.91 to 6.40 px per step. The
probe moved the camera directly by five pixels per step, so this
distance includes camera motion and does not measure vehicle speed.

The test `a_long_drawable_wait_caps_the_pan_but_keeps_all_vehicle_ticks`
uses the normal held arrow handler on an authored route. Moving the
wakes back 315 display steps preserves the phase of the 60 Hz simulation.
The control takes every step and releases the arrow for steps 19 to 21
to match the camera's 100 ms limit. Both runs must advance eight ticks
across the gap and agree on pose, simulation hash, pixels and pick IDs.

| Trace step | Wake delay (us) | Test step | Pan since step 16 (px) |
| ---: | ---: | ---: | ---: |
| 333 | 6617 | 18 | 12 |
| 346 | 5020 | 31 | 72 |
| 347 | 7407 | 32 | 78 |

In six further runs I tried deferring a sample until a presentation
report arrived or the next deadline passed. The drawable count stayed
at three throughout. Each run lasted 24 seconds. The order was default,
three outstanding reports, two, two, three, default.

| Wait threshold | Median sample to display per run (ms) | Intervals over 15 ms | Multi-step wakes |
| --- | --- | ---: | ---: |
| Default | 42.001 / 42.584 | 33 of 4,649 | 33 |
| Three | 29.535 / 29.508 | 65 of 4,627 | 70 |
| Two | 19.593 / 19.598 | 327 of 4,348 | 344 |

Intervals count distinct positive presentation times after the first
half second. Two frames shared a timestamp in one run. Earlier waits
reduced frame age but increased missed refreshes in both orders.
The app keeps its current schedule.

## Reusing known terrain bounds during pans (#1719)

The hidden-ground shortcut scans tile bounds to enclose all known terrain.
The rectangle is in map coordinates, so camera movement and zoom leave
it valid when the shade table stays the same. Reproject the cached
rectangle for each new view. A changed shade table recomputes the
rectangle before copying terrain and shroud rows.

The authored scrolling check covers 58 frames, including 2.34375-pixel
steps at 1x, reversals, diagonal and zoomed-out controls, and a change of
sight. All terrain, shroud and hit pixels match fresh draws. The previous
renderer scanned 232 tile bounds across the 58 frames. The new renderer
scans eight bounds across the two frames that establish a shade table.
The existing solid-shroud check still samples no ground on entirely
hidden views.

A pan could still copy colour and shroud columns that the margin fill
would immediately overwrite. Limit the overlap and missing-column lists
to the projected ground bounds. When sight changes, intersect the
changed span with those bounds too. The margin fill keeps off-map pixels
distinct from hidden ground.

At tick 5 in the 192 by 112 fixture, a 2.34375-pixel step at 1x copied
11,210 pixels before clipping. A fresh draw sampled 7,080. The clipped
plan copies 7,080 and samples none. The 48-step test compares colour,
shroud and hit IDs through changes of sight, zoom and direction.

For the CPU comparison, run `battlefield_frame_pacing` and
`zoomed_out_pan_frame_pacing` on the same host. Use the release tests
with LTO off and the release app with ThinLTO as described above.
Compare the renderer before bounds reuse, with bounds reuse alone and
with clipped copies. Alternate build order and repeat with and without
`OPENYR_DRAW_STAGE_TIMING=1`. The follow stage uses 1x zoom and moves
2.34375 pixels per draw, reversing every 40 frames. Include the fixed,
diagonal and half-zoom controls. Compare all frame and hit hashes and
unit poses. Exclude the first draw of each stage from timing only.
The verification report linked from #1719 records the measured times.

## Scrolling along the map border (#1753)

At low zoom a large part of the window can fall outside the map. Clip
the hidden ground fill to the map before painting the border. After
sprites, fill each block of 32 border pixels together and clear its hit
IDs. Mixed blocks and the final short block still check individual mask
values. The border is opaque even over a translucent sprite. Hidden
ground preserves the sprite's alpha.

The scrolling border test moves a 73-pixel map across a 137-pixel row
and back. A translucent sprite covers every column. The test checks
each colour and hit ID against the map and visible ground intervals,
including rows with no visible ground.

On a separate 48-frame run of the authored flat map at 193 by 113,
the first difference in work came at step 24, tick 7. Of 3,860 border
pixels, 3,840 fell in full blocks. The other 20 still needed individual
checks. Across the run, the renderer avoided 31,046 duplicate fills and
64,032 individual border checks. Colour, shroud and hit IDs matched
the previous renderer at all 1,046,832 pixels. The verification report
for #1753 compares the release camera schedules with and without stage
timing. These checks measure CPU work before display presentation.

## Drawing an uncached vehicle heading

A vehicle voxel covers one pixel. Comparing each projected depth with the
current winner removes a sort of the entire model on every cache miss.
The temporary buffer now uses eight bytes per pixel instead of four.
The existing 512 by 512 limit caps it at 2 MiB. The renderer still emits
one callback per covered pixel in row order.

To measure the complete sprite request, open a fresh sprite bank for
XMP29U2. Use the Gold team at (69, 24), tick zero. For MTNK, AMCV, HTNK,
CMIN, FV and HARV in that order, load heading 255 outside the timer, then
time headings 0 through 254 once each with `get_animated_in_cell`. Sum
rendering-thread CPU time across the six models. Alternate which build
runs first for six pairs of release runs with LTO off.

On one Mac the median for 1,530 requests fell from 1,771 ms on ec6eb179
to 1,517 ms. All six pairs used less CPU time. These measurements cover
cache misses, including projection and shadow work. They exclude window
presentation and cannot explain the long frames in #1342.

The [stationary turn check](formats/vxl.md#stationary-turn-check) and
13 extra views matched across builds for size, ground anchor, opaque
mask, colours, shadows and complete sprite hashes. The authored test
`vehicle_turn_matches_stable_depth_order_for_pixels_and_picks` compares
the clipped raster and callback order against a sorted reference.

## Preparing fog during camera movement (#1776)

Camera motion changes which ground pixels are visible in the window.
The terrain shades and fog edges depend on the player's explored and
visible cells, including neighbours outside the rendered tile list.
Compare both layers before reusing the tables. Check the fog settings,
availability of boundary masks and depleted deposit slots as well.
Installing a session clears the cache because cell positions are relative
to its terrain grid.

In `camera_motion_reuses_visibility_until_sight_or_fog_changes`, the
second draw at tick 6 moves 2.34375 pixels on each axis. The previous
renderer built both tables a second time. The test now expects one build
through the first four draws and eight across all 18, including changes
of sight and fog. It compares every colour, shroud value and hit ID with
a fresh draw. The deposit test restores and drains ore and gems with the
scout still in place and no intervening tick.

These checks cover terrain preparation before presentation. They cannot
attribute an intermittent display stall to the renderer (#1342).
