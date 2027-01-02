# Camera input

Desktop modifiers also stop an already-held keyboard pan (#393). Pressing
Alt/Option or Command/Super after an arrow clears active keys immediately;
releasing the modifier alone cannot restart the held arrow. A key release or
fresh press restores normal panning. Control and Shift keep their existing
camera behavior. Pointer pan, edge-scroll and simulation policies are unchanged.

If the pointer reaches an edge while an arrow is held, pressing Command
or Option can hand control to edge scrolling (#1610). A change of direction
starts on the step that received the modifier. Continuing in the same
direction keeps the elapsed time. Control and Shift leave the arrow in
charge. The test compares this handoff with releasing the arrow after
seven missed redraws at 100 Hz. At scroll setting 3 the first step of a
reversal moves 6 pixels, while continuing moves 48.

At the default scroll setting, arrow keys and optional edge scrolling move
the world camera at 600 framebuffer pixels per second, divided by world zoom.
Diagonal movement has the same speed as movement along one axis. Redraw
timestamps drive this presentation state. Simulation ticks, RNG and match
saves are unchanged. The first redraw establishes the clock, and a single
delayed redraw contributes at most 100 milliseconds.

After a missed redraw, a new arrow or edge pan starts on the scheduled
step when the window receives the input (#1604). Earlier missed steps
do not move the camera in the new direction. Key repeats, movement
along the same edge and a switch to an arrow in the same direction
preserve the elapsed time of a held pan. Pan input leaves the
simulation clock and next redraw unchanged.

The authored check replays the 100 Hz wake interval
[measured in #1342](https://github.com/johnnyhuy/openyr/issues/1342#issuecomment-8105628566).
The last draw uses step 16 at 160 ms. The test delivers a fresh pan
at 243.790 ms just before the draw for step 24. At scroll setting 3
the first step moves 6 screen pixels instead of 48.

If the pointer has already been on the right edge since step 14,
pressing the right arrow on step 24 keeps all eleven steps of travel
(#1606). The camera has moved 66 pixels by then and 72 by step 25.
Both cases compare the camera, vehicle pose, frame and pick IDs with
steady redraws on steps 24 and 25. The input is synthetic. The trace
supplies the timing of the delay only.

The camera uses the final direction on each overdue display step (#1743).
In the same test, hold Right from step 14. Press Down at 241.790 ms and
release it at 243.790 ms. Both events land on step 24. Moving the pointer
briefly off the right edge and back on that step has the same effect.
Resetting the clock on the first event used to lose 42 pixels. The first
clickable column of the moving vehicle landed at x = 111 instead of 69.
Both inputs now match the uninterrupted pan, including the next draw.

If the events straddle a display step, the second change starts a fresh
pan. Tests at 60, 100, 120, 144 and 240 Hz check both timings with a zoom
before the next draw and a gap longer than the 100 ms limit.

When an arrow stays down through a zoom change, missed steps use the
previous scale and map bounds (#1636). The current step uses the new
scale. All zoom events before a redraw share the 100 ms limit. Changing
the zoom leaves the simulation clock and next redraw deadline alone.

The same 100 Hz test holds Right from step 14 and zooms in on step 24.
At the new scale, the seven missed steps account for 7 x 6 x 1.2 = 50.4
pixels of travel. The current step adds 6 pixels. Applying the new zoom
to every step gave 48 pixels instead of 56.4 and left the first clickable
pixel of the test van at x = 93 instead of x = 84. The test also compares
wheel zoom with regular redraws at its own scale factor of 1.1.

A wheel zoom also ends pointer scrolling. With no arrow held, the missed
steps of an edge pan still use the previous scale and bounds (#1732).
The zoom then disarms the edge, so the current step adds no travel until
the pointer moves again. A corner follows its free axis as it does on a
redraw.

The test puts the pointer on the right edge or in the bottom-right corner
after step 16 and turns the wheel at 243.790 ms. Zoom starts at 1/1.1 with
four screen pixels left to the south limit. The straight pan covers 42
screen pixels at the old scale, or 46.2 map pixels. The corner covers
44.267 map pixels east and 4.4 south. Both used to stay at zero. After
zooming in, the first clickable vehicle pixel was at x = 219 instead of
173 for the edge and 175 for the corner. Zooming in and out now matches
regular redraws at steps 24 and 25, including the frame and click targets.

At 25% and 400%, turning the wheel past the limit stops edge scrolling
even though the scale stays the same (#1736). The camera applies the
missed steps before disarming the edge. A held arrow stays active and
keeps its travel for the redraw.

On the same schedule the straight pan used to lose all 42 screen pixels
at both limits. At step 24 the first clickable vehicle pixel now matches
regular redraws at x = 68 at 25% and x = 230 at 400%. The 25% test uses a
256 by 224 play area so the map still scrolls. Its corner pan hits the
south limit on the third missed step and continues east for four more.
At 400% both axes stay free for all seven steps.

A held corner pan can reach a map boundary during a gap (#1612).
The camera checks the available axes after each missed display step.
Once the bottom edge blocks southward travel, for example, a south-east
pan continues east at full speed from the next step. Holding two arrow
keys keeps the original diagonal input. Both paths retain the 100 ms cap.

On the same 100 Hz schedule, the test starts four screen pixels above
the south limit. Step 17 moves right by 6 / sqrt(2) pixels and reaches
the boundary. The next seven steps add 42 pixels. On step 24 the camera
has moved 46.243 pixels right and the first clickable vehicle pixel is
at x = 153. A single diagonal move over the whole gap used to leave it
at x = 165.

An arrow press or a pointer moving from the corner to the straight edge
can continue this pan before step 24 draws (#1724). The input handler
checks which axis would still be moving after the skipped steps. If it
matches the new direction, those steps count towards the same 100 ms
limit as the redraw. A reversal or a switch to straight scrolling before
the boundary still starts on the current step.

The authored test presses Right or moves up the right edge at 243.790 ms.
Checking only the direction at step 16 lost all seven skipped steps.
At tick 16 the camera moved 6 pixels and the first clickable vehicle pixel
was at x = 193. Both handoffs now match regular redraws at steps 24 and
25, including the camera position, frame, click targets and simulation
hash. The respective distances are 46.243 and 52.243 pixels, with the
first vehicle pixels at x = 153 and 148. The recorded wake times supply
the delay. The handoffs are synthetic.

Both axes can stop during the same gap (#1729). The test starts 28
screen pixels from the west and south limits. Seven diagonal steps of
6 / sqrt(2) pixels per axis reach both limits by step 23. At 243.790 ms
the test presses Left or moves the pointer to the left edge. Either
continues the outward pan. A move back into the map still starts on the
current step.

At step 24 (tick 16), checking only the remaining direction used to lose
all 28 pixels south and 22 pixels west. The first clickable vehicle column
was 377 instead of 399. With the corner position preserved, the entire
frame and click map match regular redraws.

Several events can arrive on one overdue display step (#1730). The
camera remembers the initial corner and uses the final direction on
that step. It settles the earlier movement before the next step, a zoom
or a redraw. A drag or recentre replaces the old position.

In the south-east test above, pressing Right at 241.790 ms, releasing it
at 242.790 ms and pressing Left at 243.790 ms all fall on step 24. The
reversal moves 6 pixels west, just like pressing Left alone. Previously
the first press applied the skipped steps immediately. The camera ended
34.243 pixels east and 4 pixels south. At tick 16 the first clickable
column was 165 instead of 205. Moving the pointer from the right edge
to the left on the same step had the same effect.

If the two held keys are Right and Down, the new diagonal starts on the
current step in either order. The earlier pointer would have been moving
east along the south boundary. The first diagonal step moves 4.243 pixels
east and stops after 4 pixels south. A reversal on the next display step
keeps the earlier travel even if the window has yet to draw.

When the 100 ms camera budget ends part way through a display period, the
corner preview keeps a full current step for the redraw (#1733). The leftover
fraction belongs to the last missed step. A later zoom then uses the new
scale for that reserved period, matching the held-arrow path in #1636.

The authored check starts two screen pixels above the south limit, with the
pointer in the bottom-right corner, scroll setting 3 and zoom 1/1.1. After
step 16 it sets the display period, waits the given gap, presses Right,
zooms by 1.2 and draws. Uncapped gaps of 14 periods at 144 Hz and 10 periods
at 100.001 Hz already left a full current step of 4.167 and 6.000 pixels.
On the earlier helper, 15 periods at 144 Hz left 1.667 pixels for the new
scale and 11 periods at 100.001 Hz left 0.001 pixels. Both capped draws now
keep the full current step. Without a zoom, eastward travel stays 58.780
and 58.243 pixels, and a longer gap cannot spend more than 100 ms.

A mouse button or unit order key can arrive before the first redraw
after a gap (#1607). OpenYR processes the earlier missed ticks with the
orders already in the queue. It reserves the current display step for
the redraw. A new order waits for the first tick on that step or later.
The displayed frame supplies the click target. The live session
checks ownership and sight. Camera movement stays on the redraw clock.

All events before one redraw share the 250 ms limit. For example, at 100 Hz
a one-second stall leaves at most 240 ms for the missed steps and 10 ms
for the redraw. Pausing or replacing a match clears the elapsed time.
If an earlier tick ends the match, the result screen does not receive
the triggering event.

In the same 100 Hz test, a click at 243.790 ms reached the simulation on
tick 12 instead of 16. The first displayed heading was 178 instead of
162. Shifting the gap by 700 ms placed a stop during the drive. The
vehicle stopped at (16.0625, 17.9375) instead of (16.375, 17.625).
Both inputs now match regular redraws on the first two frames for pose,
simulation hash, pixels and pick IDs. The inputs are synthetic and the
timing rule is an OpenYR consistency check. Original input timing
remains unmeasured.

A queued redraw can run between input and the next scheduled sample
(#1771). Processing missed ticks clears the previous interpolation. The
window uses the fraction already accumulated on the new tick to draw the
vehicle and its click map. A following camera tracks that pose. The next
scheduled sample still owns the new order and any new pan direction.

In the authored 100 Hz test, the last scheduled update runs at 670 ms
and Stop arrives at 710.1 ms. Input catches up through 700 ms. At 60 ticks
per second this reaches tick 44 with fraction zero. The queued draw used
to show the end of tick 44 before the scheduled draw showed fraction 0.6.
At 150% zoom the leftmost clickable pixel moved from 144 to 142 and back
to 144. It now moves from 137 to 142 to 144, as with regular updates.
Stop takes effect on tick 45 in both runs.

If an arrow or an edge pan was already moving the camera, the queued
redraw also applies the travel through the last processed step (#1774).
At scroll setting 3, holding Right from step 65 in the same test gives
three missed steps of 6 pixels each. The queued draw used to leave the
camera at step 67 and show the first clickable pixel at x=119. It now
shows x=101, then 100 and 96 on the next two scheduled samples. A press
on the right edge gives 101, 100 and 98 because the van keeps moving.
Both runs match regular updates for the entire frame and click map.

A repeated redraw spends no extra time. A later pointer move cannot
advance the camera past the time processed for the order. The camera
reserves the period recorded at input even if the window moves to a
display with another refresh rate. The same 100 ms limit covers the
queued and scheduled draws together. These are authored OpenYR cases.

At 100 Hz a click at 703.790 ms can arrive while tick 39 is still on
screen (#1609). The displayed vehicle has not reached the clicked cell.
At tick 43 the simulation has moved it into that cell. Picking the later
position changed Move to Select on 13 of 28 redirects in the test route.

A painted body takes priority. Bare ground and box selection use the
ground positions from the same frame. The live match still checks
ownership, sight and survival. When drawing and presentation coincide,
OpenYR keeps the positions before processing the first missed tick and
replaces them on the next draw.

On macOS, drawing can finish several frames before the image appears.
In [the 100 Hz run](https://github.com/johnnyhuy/openyr/issues/1640)
the display showed frame 448 while the app had submitted frame 451.
A click at (398, 377) selected the visible vehicle on the first frame
and ordered a move on the second.

Each Metal drawable reports when it appears. OpenYR keeps the body IDs,
camera projection and visible unit positions together. A button or key
event starts with the last confirmed frame. Hover feedback for a new
draw uses that draw's own positions. A dropped frame or an
older callback cannot advance the display to the wrong image.

The app keeps at most eight earlier maps and the current draw. A new
surface size, a menu transition or a replacement match clears the history.
Without a matching presentation report, input uses the current draw.

The callback can arrive after the display changes (#1641). At 100 Hz
the screen showed vehicle 104 at (544, 362) on tick 57. The last report
still described tick 56, when that pixel was clear ground.

A world click targets the frame visible at button down. Selection and
movement orders commit on release. On macOS a left press can wait in AppKit
while the screen changes (#1645). At tick 58 the vehicle at (517, 381)
moved off the pixel before the handler ran 10.309 ms later. In another
sample the app drew frame 893 before handling a press on frame 886.
The display had advanced to frame 889 in 27.791 ms.

The app compares the native event time with Metal display times only
when the window, button and mapped pixel agree. If the event is missing,
its time is invalid or the press predates the retained maps, the app
uses delivery time. Two presses in the native test arrived eight draws
after their target frame. The authored test now checks selection
after seven and eight newer draws and the fallback after nine. Nine
1280 by 800 body maps use 35.16 MiB, excluding unit positions. This
caps memory even when the window is hidden.

Repair, sale and placement act on button down. They use the same native
time and pixel checks, then read any available drawable times before
choosing a camera and hit map. The current match still determines whether
the order is valid. A sale cannot transfer to the building now under the
pointer if the original target has gone.

In the authored test for #1748, two views appear at 1.00 and 1.04 s.
The press at (236, 240) occurs at 1.02 s and arrives at 1.05 s. On
`4eb9cb55` both service orders at tick 4 targeted building 2 instead of 1.
Placement shifted from (6, 6) to (7, 6). With the press frame, the
previewed target receives one order at tick 5 in either pan direction.
This test supplies both display times.

If a drawable still reports zero, the app compares the buildings or
placement sites in the possible views (#1751). Matching targets act
immediately. When targets differ, the app keeps the camera and the
painted ID at the pressed pixel in each view. It checks again during
hover and redraws. A report can settle the order before release. The
next input or the first simulation tick commits it at the latest.
The current match still decides whether the command is legal.

In the same fixture, hold the first report until after button down.
On `becf19b3` all six orders used the delivery view. When the time
arrives before release, the orders and tick 5 state now match the
on-time run in both directions. If neither view has a timestamp by the
deadline, the fallback is the draw current at delivery. A third view
at 1.06 s cannot redirect the sale. These are injected times. Physical
latency and reports that miss the deadline remain open in #1641.

For clicks that act on release, each candidate keeps the camera, unit
positions and a square of at most 13 by 13 IDs. The six pixels either side cover
the existing click tolerance. The release pixel decides the hit within
that square. A wider drag uses the release frame for box selection.

On release the app takes the latest confirmed frame that appeared at or
before the press. A repeat presentation of the same map retains its
first display time. A dropped frame has no display time. The app checks
current sight, ownership and survival before accepting the target.

If the callback is still pending, release reads Metal's
[`presentedTime`](https://developer.apple.com/documentation/metal/mtldrawable/presentedtime)
from up to nine recent drawables (#1641). Weak references leave the
drawables available for recycling. The app drops a reference when the
same drawable is acquired again and ignores timestamps earlier than its
current acquisition.

Metal can still report zero at release. The app considers drawables
acquired by button down between the last confirmed frame at or before
the press and the first confirmed frame after it. Callbacks can arrive
out of order. A report after the press rules out newer submissions but
leaves any gaps before that report open.

The app keeps the click if a pending frame can change the painted ID.
On bare ground it also checks the projected cell and nearest unit using
each frame's camera and anchors. Two different cells can still select
the same friendly unit immediately. The comparison uses the same distance
and visibility rules as the order handler and skips route finding.

A redraw can interpolate motion without advancing the simulation. In
that case the app checks for a display report before interpolation, after
drawing and after submission. The check before submission can read the
time before Metal reuses the drawable. Ordinary pointer movement within
the framebuffer also checks for a report. While the result is uncertain,
the pointer can move freely and the click keeps its release position.
Window notifications such as pressure, visibility and theme changes
also check for a report without forcing a decision. A button, wheel,
key or modifier event, a change to pointer tracking or the first
simulation tick commits the click using the best report available.
Pressing the right button or leaving the framebuffer commits the click
before pointer tracking is cancelled.
Even when a wake runs several ticks, the order goes into the first one.
The renderer never waits for a callback.

In the authored case step 64 appears at 1.04 s, the button goes down
at 1.05 s, and the callback is still pending at release. The leading
edge selects the van and the pixel it just left still orders a move.
When Metal first returns zero and reports step 64 after release, both
clicks give the same selection and simulation hash at step 69 (tick 43)
as an immediate report. A permanently missing timestamp falls back once.

The same fixture moves the pointer from the released pixel to (127, 291)
and then (186, 267) before the report arrives (#1708). On `c53c413`
the first motion committed a move instead of selecting the van at
(158, 286). Both motions now leave that click at its release point.
Selection at the leading edge, a move on vacated ground and a changed
destination all match the on-time control at tick 43. A separate test
starts a right drag or leaves the framebuffer before the report arrives.
Both paths commit once using the last confirmed frame.

In #1746 we injected a pressure, visibility or theme notification between
release and the report. On `8cd1df87` each event queued a move at
(158, 286) and lost the move at (114, 290). The six cases now match
the on-time orders, selection and tick 43 state hash even if the event
repeats. The fixture controls the order of events. It cannot tell us how
often a player encounters that sequence.

For the native comparison we used a 1280 by 800 window on a 120 Hz Mac
display. The camera reversed every 40 display steps over a moving vehicle.
The probe posted synthetic AppKit presses to its own window during a draw
and released them three draws later. A separate Metal handler recorded the
presentation times. At 120 Hz before the change, 1,030 complete clicks
matched the displayed frame. Five lacked a complete event record.
One crossed a frame boundary while the probe chose the target pixel. We
checked the frame for that click and excluded it from body comparisons.

We also scheduled 100 draws per second on the same 120 Hz display.
All 1,035 queued clicks in three 24 s runs with the extra check matched
the frame at button down. The median time from posting to the handler
was 5.960 ms. The display advanced before delivery on 613 clicks.
The target pixel changed frames during setup on 44 clicks. The other
991 all selected the intended vehicle.

To exercise the shorter interval in #1641, we sampled a press and
immediate release directly in the picking code after each submission.
We alternated between a newly covered pixel and one the vehicle had
left. We compared both decisions for each sample with the independent
display time.

| Samples | Wrong frame at release | Wrong frame after one more check |
| ---: | ---: | ---: |
| 2,340 | 37 | 8 |
| 2,342 | 48 | 4 |
| 2,347 | 36 | 7 |

All 121 initial misses had a zero drawable time. The extra check
recovered 59 vehicle pixels and 43 clear pixels with no new misses.
Of the latter, 27 ordered movement and 16 selected the vehicle through
the existing nearest-unit rule in its cell. The comparison measures
frame choice separately from the resulting action.

The median interval from the initial read to the decision was 4.214 ms
on these deliberately short clicks. The median display interval was
8.333 ms and the 95th percentile was 16.666 ms. On 19 samples the report
still arrived too late. The test measures a software event path on one
Mac. Physical mouse latency and the cause of long display gaps remain
unmeasured here.

### Redraws between release and the next tick

At step 68 the authored van is 0.8 of the way through tick 42.
Switching to 10 ticks per second while drawing at 100 Hz leaves step 69
free to draw without a tick. On `c1eece8d` a report during that draw
came too late. Clicking (158, 286) issued a move at tick 43 instead of
selecting the van. Both that click and the vacated pixel at (114, 290)
now match the timely control at step 70. A separate test with no report
through tick 46 checks that the first of four ticks receives the order.

We replayed the same 7,029 samples through the two versions of the
picker. Each replay kept the two recorded IDs at the click pixel, the
initial drawable read, the press time and the presentation callback.
The second Metal observer supplied the reference frame. We used the
original decision time, the end of drawing, submission and the next
press as checkpoints. A wake with a tick stopped at the original decision.
The last sample of each run kept its original deadline.

| Recorded run | Clicks | Wrong before | Wrong after |
| --- | ---: | ---: | ---: |
| 1 | 2,340 | 8 | 8 |
| 2 | 2,342 | 4 | 2 |
| 3 | 2,347 | 7 | 1 |

The control reproduced every recorded frame choice. The new checks
recovered two vehicle pixels and six vacated pixels. No previously
correct choice changed. Ten remaining callbacks arrived after the next
simulation update and one during it.

The replay deferred 1,385 decisions. The median time from the first read
to the decision across all samples rose from 4.214 to 4.732 ms. The 95th
percentile rose from 5.862 to 9.686 ms. These are estimates from the
recorded schedule. The replay cannot measure new frame pacing, later
drawable reads, extra candidate maps or physical input latency.

In a [follow-up on a Mac](https://github.com/johnnyhuy/openyr/issues/1641#issuecomment-8216308000)
we ran three 24 s trials at 100 Hz on `50828d1e`. A second Metal observer
confirmed the frame and action for all 6,978 synthetic clicks. The first
read saw the older frame 16 times. Using it immediately would have
changed six selections to moves and six moves to selections. All 16
callbacks arrived at least 3.376 ms before the next tick. The median
time from synthetic press to decision was 5.555 ms and the 95th
percentile was 10.090 ms. This probe recorded decisions without sending
orders. It did not reproduce the 11 late callbacks from the earlier
replay or measure physical mouse latency.

### Late reports at the ends of the search

The earliest retained frame can still be waiting for a display time after
the last confirmed frame before the press leaves history (#1712). Compare
pending targets with the frame that would receive the click on delivery.
If there is no report by delivery, compare with the current input frame.
A later report can also belong to a repeat of the same image (#1713).
Check that image for an earlier pending presentation before excluding the
images that follow it. A single draw settles as soon as its callback
reports a time, even if a direct read of the drawable still returns zero.

In the authored 100 Hz pan, the van covers (158, 286) at step 64. It
appears at 1.04 s and the press occurs at 1.05 s. On `0393a98d`, after
eight newer draws a late report sent the van to (15, 19). With two
presentations of step 64 and the 1.06 s report arriving first, the same
press sent it to (14, 18). Both cases now select the van when the first
display time becomes available after release and before tick 43.

The history check compares orders, selection and simulation hashes with
timely reports at seven and eight newer draws. Nine newer draws still
evict the map. At (124, 248) both candidate frames give the same ground
destination, so release commits immediately. With no report by the first
tick the disputed click uses the delivery frame once. These are controlled
schedules. They do not measure how often either case occurs on a live Mac.

### Ground clicks during a pan

The authored van crosses a cell boundary between steps 62 and 64
(#1704). Both frames have an empty body pixel at each point below.
Step 64 appears at 1.04 s. The press is at 1.05 s and the drawable
reports its time after release, before tick 43.

| Pixel | Step 62 | Step 64 |
| --- | --- | --- |
| (134, 302) | Move to (15, 19) | Select the van in (15, 19) |
| (92, 278) | Select the van in (14, 19) | Move to (14, 19) |
| (124, 248) | Move to (13, 17) | Move to (13, 18) |
| (128, 302) | Select the van in (14, 19) | Select the van in (15, 19) |

The first three clicks now match the commands and tick 43 state of a
timely report. The last selects immediately. A separate test delivers
the report for step 67 before step 64. The leading edge and vacated
ground still use step 64. These are controlled schedules. The earlier
Mac replay only sampled points where the two painted IDs differed.

The test van is at (127, 291) on step 62 and (186, 267) on step 68.
At tick 42 a click at the first point must select the van until the
new frame appears. After presentation that point must issue a move.
The delay follows the observed spacing. The van and clicks are synthetic.

Long pans retain fractional map coordinates between redraws (#1390). Terrain
and sprite anchors use the same position. At 120 Hz and 1.5x zoom, the camera
moves five screen pixels per frame even far from the map origin. Explicit
recentring resets both axes to the requested position, even if the rounded
coordinates match the previous view (#1494). An authored radar test returns
to the same target after a subpixel pan and restores the frame and body hit
at tick 4. Radar, base and unit navigation, team centering, follow and initial
match framing use this reset. Bounds still apply to the view.

The Controls page in both the front menu and paused match offers an edge-scroll
toggle. It starts off and persists in the existing interface preferences file.
Older preferences without the field still load with edge scrolling off. This
setting belongs to the interface and is not part of a match save.

When a keyboard zoom adjustment reaches 25% or 400%, focus moves to the
opposite zoom control (#1315). Holding Enter keeps the endpoint, and a fresh
Enter reverses direction. Interior adjustments keep the focused control.

When enabled, edge scrolling uses the outer 12 framebuffer pixels of the world
viewport. The right edge is immediately before the sidebar; the sidebar itself
and any surface letterboxing do not scroll. Corners move diagonally. A viewport
narrower or shorter than 24 pixels has no edge zone. Window coordinates use the
existing pixels surface-to-framebuffer conversion, so map zoom does not change
the edge width. This does not add pointer confinement on macOS.

Edges require a focused window, an ongoing match, and fresh pointer movement
inside the window after focus loss, window leave, menu entry or gesture
cancellation. Menus, left/right presses, box selection, right dragging and radar
dragging suppress edge movement. Held sidebar category tabs also retain
pointer ownership outside the panel (#356), suppressing edge and wheel
actions until release or cancellation (`docs/window-input.md`). Arrow panning takes priority and cancels mouse
gestures; zooming also cancels gestures. Releasing a stale press after either
operation cannot issue a world order. Right dragging retains its own pixel-delta
movement and applies the same bounds.

Right drags retain the pointer displacement in screen pixels on each axis
(#1550). Project the original ground edge or unit anchor first, then apply
the displacement. This preserves half-pixel rounding when the window sends
a drag as several smaller events. Terrain reuse, body hits, box selection
and the inverse pointer mapping use the same projection. At a boundary
only the blocked axis drops its excess movement, so reversing by one pixel
moves inward immediately. Changing zoom keeps the current map origin.

In the authored 800 x 600 scene, a marker at map x 8401 starts at screen
x 314 with camera x 8192 and zoom 1.5. The first two pixels stay inside
the click threshold. The third moves the marker to 311 and the fourth
to 310. At the fourth event the old renderer jumped to 309. The check
also compares the clickable body on the return path and after a single
ten-pixel movement. Separate tests cover split diagonal movement at six
zoom settings. These are framebuffer inputs with no physical mouse or
original-game timing measurement.

Every live redraw constrains the visible world rectangle to the complete rendered
map raster, excluding sidebar width. The precise pan origin clamps on each axis
and edge-scroll availability uses the same position (#1499). At an edge, a
blocked outward step preserves the frame and unit hit, and the first reverse
step can move inward. If the viewport exceeds a raster dimension,
that axis stays centered with equal margins. Radar and team centering still
request the drawn ground position, including terrain height; the redraw clamps
requests near the boundary. Zoom retains the existing top-left anchor until
the bounds require adjustment. Bounds do not crop to LocalSize or the isometric
playable diamond, so authored border terrain and raster padding remain visible.
The rectangular bounds, speed, edge width, default, zoom anchor and stall cap are
native policies pending controlled original-game observation in #97/#98.

World wheel input applies a factor of 1.1 raised to the signed line delta
(#638). Fifty vertical pixel units equal one line. Opposite movement restores
the zoom within floating-point precision unless an endpoint clipped the
gesture. Split packets compose to the same zoom, and a reversal at either
endpoint responds immediately. Sidebar wheel input still scrolls its own list.

Asset-free tests cover equal one-second movement at 30/60/144 Hz, zooms
0.25/1/1.25/4, diagonal speed, delayed frames, oversized viewports, raster bounds,
sidebar exclusion, invalid pointer coordinates and preference compatibility.
The two retail camera tests read `OPENYR_GAMEDIR` when set (#458).
An explicit missing directory fails the checks. When unset, both checks use
the standard home install and skip if it is absent.
The retail EB1 test drives the shared redraw/zoom/menu handlers, checks focus,
modal and gesture guards, and compares complete match save bytes before/after.
`OPENYR_CAMERA_INPUT_PROOF=<external-dir> cargo test -p yr-app --bin openyr
camera::tests::retail_camera_handlers -- --nocapture` exports shared-compositor
frames and camera/tick/hash receipts outside git. The off-raster request frame
shows the old unrestricted camera behavior before the new redraw constraint.
Linux resized-window margin routing and compact-client framebuffer sizing are
checked in [window-input.md](window-input.md). Resize changes the viewport
bounds while preserving map zoom; initial match centering uses that viewport.
Physical macOS input and Retina delivery remain in #97;
original cursor calibration remains in #98. Native static green/slashed
edge arrows now use the same guarded, bounds-aware direction as camera motion
(`docs/formats/cursors.md`). A partially blocked corner moves along its
remaining axis at cardinal speed; a fully blocked arrow consumes left clicks
without a world command, as do green scroll arrows.

## Right-drag activation

Right dragging crosses its native click-jitter threshold when Manhattan
displacement from the press exceeds two framebuffer pixels (#259, #97).
Activation uses the press position rather than individual event deltas, so
one-pixel motion events can form a drag. The first pan includes all accumulated
press displacement; subsequent pans use incremental event deltas, divided by
world zoom and constrained by the existing raster bounds.

Once activated, a gesture stays a drag until release or invalidation, including
when returning to the press position or moving against a map boundary. Its
release preserves selection. Motion confined within the threshold remains a
right click and retains the existing mode/selection cancellation. Focus, leave,
resize, modal, zoom and keyboard-pan cleanup retain their existing policies.

Asset-independent handler regressions cover 27 layout/zoom/direction cases,
small-step out-and-back motion, click jitter, bounds and stale releases.
`OPENYR_SMALL_DRAG_PROOF=<directory>` exports four shared-compositor frames and
state receipts from a synthetic colored-grid fixture, without a session or
retail art. These check camera transformation and transient selection/queued
command preservation, not retail simulation/save reconstruction or physical
macOS/Retina delivery. Original-game threshold calibration remains open.

## Camera keys interrupt gestures before redraw

World arrow-key dispatch cancels existing pointer tracking immediately (#284,
#97), before the redraw handler computes movement. A mouse release arriving
between key-down and redraw cannot finish the old box selection or right click.
Held-arrow redraw cancellation remains in place. Camera speed, elapsed-time
policy, zoom and bounds are unchanged; selected IDs, queued intents and command
modes survive this pointer cleanup.

The existing focused/synthetic-key and suppressed-repeat guards run first.
Menu arrows retain menu navigation. Releasing the last held direction
allows a fresh pointer gesture. This is a native event-ordering
policy, not original-game timing calibration.

Asset-independent native dispatch checks cover 48 arrow/gesture/layout cases,
stale releases before any redraw, focus synchronization, menu navigation and a
fresh box after key-up. `OPENYR_CAMERA_KEY_PROOF=<directory>` exports actual
fallback compositor frames and state receipts. The synthetic fixture has no
Session or retail art, so it does not establish retail command/save behavior,
physical Mac/Retina delivery, audio or original-game parity. Simulation and save
formats are unchanged.

## Held keyboard pan owns new world gestures

A nonzero held-arrow direction rejects new world Left/Right presses before
pointer routing (#286, #97). An ignored click, box or right drag cannot change
selection, queue an order, cancel a command mode or move the camera between
redraws. Mouse releases stay inert because no gesture was armed. Pointer motion
still updates hover position, while camera movement remains in the existing
time-based redraw path.

Input ownership and redraw use the same net direction. Opposing arrows with
zero net direction allow world gestures. If releasing one of the opposing
arrows resumes pan, key-up immediately clears left, right and radar camera
gestures before the next pointer event (#526). Sidebar holds survive this
handoff. The sidebar and menus keep their existing
routes; keyboard panning does not disable production or menu navigation.
Empty-selection radar clicks are camera gestures and follow the same
ownership rule (#520). Radar orders for selected units remain available.
Pressing a new camera arrow still cancels an existing pointer gesture.
During an active pan, redraws clear world gestures while leaving sidebar
presses and partial wheel input intact (#514). Operating-system repeats
of an already-held arrow also preserve sidebar input. Original-game
comparison of this native input policy remains open.

Asset-independent handlers cover 60 arrow/layout/command-mode combinations,
new left-click/box and right-click/pan sequences before any redraw, opposing
keys, key-up recovery, sidebar routing and menu navigation.
`OPENYR_KEYBOARD_PAN_PROOF=<directory>` exports synthetic shared-compositor
frames and input receipts. The fixture has no Session, entities or retail art;
it preserves transient selection/queued-intent sentinels rather than verifying
retail commands or reconstructed saves. Physical Mac/Retina input, audio and
original-game parity remain unverified.

World feedback now follows the same held-key ownership (#298): a nonzero net
arrow direction suppresses actionable cursor kinds and prospective hover
brackets before redraw. A tracked right press suppresses these previews even
before it becomes a pan. Key-up restores the resolver result without clearing
selection, intents or command modes. Asset-independent native Session tests
check actual queued orders and unchanged encoded saves, extending the earlier
Session-free camera dispatch coverage. The cursor format notes describe the
synthetic visual proof and its limits.

## Base navigation

The public [RA2 manual, Basic Keyboard Functions, printed page 2](https://static.wikia.nocookie.net/cnc_gamepedia_en/images/3/3b/CCUC-RA2-pcMANOLeUS.pdf/revision/latest)
maps H to Center tactical map on base. OpenYR now uses a deliberate H to center
the bounded world viewport on the drawn ground center of its lowest-ID living
owned construction yard (#318). Terrain lift, zoom and sidebar width use the
existing camera projection. If no owned yard is available, the view stays put
and the feedback strip explains that no construction yard is available.

This intentionally changes the earlier native H binding. Harvest remains on
Ctrl+H with the same eligible-unit commands, acknowledgement and command-mode
cleanup. S still stops selected units. Menu name fields still receive ordinary
H text; repeats, synthesized/unfocused events, tracked Shift/Command chords
and ended matches cannot trigger base navigation. Ctrl+Shift+H and
Control+Command+H do not issue either action.

Base navigation cancels old pointer/edge tracking and team-recall timing. It
preserves selected units, assigned teams, queued valid commands, zoom and armed
placement/repair/sell/attack-move modes, as the existing camera keys do. An old
mouse release cannot issue an order or clear the retained selection. The notice
uses the existing native two-second feedback channel and has no world marker.
Simulation, match saves and camera speed are unchanged.

The manual establishes H's action. Choosing the oldest owned yard, having no
other-building fallback or yard cycling, notice wording/timing, raster bounds
and the Ctrl+H alias are native policies pending original comparison in #97.
Authored Session regressions cover elevated target projection at three layouts
and zooms, bounds/oversized views, multiple/destroyed/enemy yards, pointer
releases, mode preservation, input guards, Save text and actual Ctrl+H Harvest
commands with exact Session bytes. These do not establish retail pixels,
original-game timing, physical Mac/Retina delivery or audio-device behavior.

## Follow a selected unit

The [Yuri's Revenge manual, printed page 5](https://gamepedia.cursecdn.com/cnc_gamepedia_en/8/8e/Red_Alert_2_-_Yuri%27s_Revenge_-_English.pdf)
maps F to Follow and says the viewpoint follows the selected unit. Native F
now toggles follow for the lowest stable ID among living owned selected units
(#337). Mixed selection is preserved; enemy, neutral, building and stale IDs
cannot become the target. An ineligible selection reports `Select a unit to
follow`. Entry and toggle-off report `Following unit` and `Follow stopped`
through the existing two-second feedback channel.

Entry cancels old gestures, type/team press timing and placement/service/
attack-move modes. Each redraw centres the displayed unit position, including
terrain lift, in the area left of the sidebar. Follow retains the current
zoom. Stationary updates need no new composition. Following is transient
interface state and leaves simulation commands, RNG and saves unchanged.

For an odd width or height, Follow aims at the middle pixel on that axis
(#1388). A half-pixel target could round in either direction as the unit
moved, shifting the sprite and its clickable pixels together. Map bounds
still use the full visible area. The authored van test checks the same body
pixels during straight travel at 1.5x zoom in an 805 x 601 window. Set
`OPENYR_FOLLOW_PROOF` to an existing directory to capture frames 84 to 220
from `follow_keeps_the_moving_body_on_one_pixel_in_an_odd_viewport`.

F respects focused/deliberate/nonrepeat, tracked modifier and ongoing-match
routing, and cannot interrupt a held keyboard pan. Menu text editing retains F.
Existing pointer/camera cleanup stops follow, including manual arrow input,
right press/drag, zoom, team/type/base/next-unit navigation, mode switches,
focus/leave/resize and menus. Explicit recentering and new world left presses
also stop it; a new edge-scroll intent stops it even at a blocked boundary.
Missing/dead/unowned/deselected targets and absent/ended matches end following
on the next camera update. Ordinary sidebar production can continue; picking
up a READY structure stops following before placement. Follow does not resume
automatically after cancellation or a load/menu transition.

The key and following behavior are documented by the manual. Target choice,
toggle/cancellation policy, exact centering/bounds, guards and notices are native
choices pending original-game observation. Authored checks cover sixteen moving
layout/zoom sequences, subcell/height/bounds cases, sixty cancellation cases,
eleven guards, mixed selection and actual sidebar/READY/assigned-team behavior.
Each camera update preserves complete post-step Session bytes, selection,
zoom and pending orders. `OPENYR_UNIT_FOLLOW_PROOF` with `cargo test -p yr-app
--bin openyr unit_follow -- --nocapture` exports shared-compositor frames and
state receipts. These use authored fallback art; retail/original behavior and
physical Mac/Retina delivery remain unverified under #97/#98.

## Match entry framing

Direct window startup and completed menu match loads now frame the lowest-ID
living owned construction yard (#379). Without a yard they use another living
owned building, then the lowest-ID living owned unit; an empty owned force falls
back to the map center. Fresh starts, restarts and restored matches share this
policy. Saves do not contain camera coordinates, so loading frames the current
owned force rather than restoring a historical view.

Framing uses the drawn ground anchor, existing terrain lift and sidebar exclusion,
retains zoom, and clamps to the rendered raster. It issues no input, feedback or
simulation command and changes no save fields. H keeps its yard-only policy.
These are native startup choices; original-game framing and physical Mac/Retina
behavior remain uncalibrated in #97.

The EB1 elevated-camera check uses `OPENYR_GAMEDIR` when set (#545).
It verifies the drawn terrain-lifted anchor, click and box selection, and exact
save bytes across 36 scale, zoom and viewport combinations. A missing explicit
directory fails the check. The standard home install remains optional when the
variable is unset.

## Camera places (#1921)

Ctrl+F1 to Ctrl+F4 store the center of the view and F1 to F4 show it again at
the current zoom. The manual lists the four places. Whether the original game
keeps them in a save is not known from public sources. OpenYR keeps them for
the match on the screen only, so loading, a restart and the front menu clear
them, and nothing of them goes into the match or its saves.

The manual gives F5 to F12 to taunts and M to the previous unit. OpenYR keeps
F5 and F9 for the quick save and M as it was.
