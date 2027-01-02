# Contextual cursor canvases

YR resolves `MOUSE.SHA` from `RA2MD.MIX/CONQMD.MIX`; RA2 resolves
`MOUSE.SHP` from `RA2.MIX/CONQUER.MIX`. Both are ordinary TS/RA2 SHP
canvases with index 0 transparent. The YR file has 517 frames of 55x43;
the RA2 file has 450. Independent decoding shows that the first 450 YR
canvases match RA2 exactly. `MOUSEPAL.PAL` is a 768-byte palette in
`RA2.MIX/CACHE.MIX`; the sidebar and theater palettes are incorrect here.

The application reads through the VFS, preferring `MOUSE.SHA` and using
`MOUSE.SHP` only when it is absent. It accepts the observed canvas and
frame counts before decoding, bounding the RGBA cache to 4,890,820 bytes.
It reuses the hostile-header SHP parser. A malformed/missing optional
sheet or palette retains the system pointer rather than hiding it.
The window also retains the system pointer for fully transparent cursor frames (#1291).
The compositor and window use the same frame selection, including the current
match tick and game speed for contextual cursors.
The same framebuffer clip keeps the system pointer visible for fully clipped cursor frames (#1293).
If a visible fragment remains, the software cursor still draws those pixels.
Match setup checks Cancel before reading the cursor art, between batches of
16 frames and before handing off the finished cache (#913). Cancelling
discards the partial cache. A retry produces the same RGBA canvases.

## Native state mapping

The following zero-based frame groups were inspected in decoded contact
sheets. Their shapes and colors support these native assignments; the
building observations below cover part of #98.

| Native state | First frame | Count | Inspected shape |
|---|---|---|---|
| Pointer | 0 | 1 | White arrow, top-left origin |
| Scroll N/NE/E/SE/S/SW/W/NW | 2 | 8 static directions | Green arrows |
| Blocked scroll N/NE/E/SE/S/SW/W/NW | 10 | 8 static directions | Slashed arrows |
| Select | 18 | 13 | Green contracting ring |
| Move | 31 | 10 | Green rotating outward arrows |
| Blocked | 41 | 1 | Slashed movement arrows |
| Attack | 53 | 5 | Red targeting ring |
| Attack-move | 404 | 9 | Rotating red/green target |
| Building entry | 89 | 10 | Gold stacked downward chevrons |
| Blocked entry | 99 | 1 | Slashed chevrons |
| Deploy vehicle or evacuate building | 110 | 9 | Gold folding arrows |
| Blocked deployment or exit | 119 | 1 | Slashed arrows |
| Harvest (provisional) | 90 | 9 | Gold stacked downward chevrons |
| Engineer repair | 150 | 20 | Green wrench |
| Sidebar repair | 170 | 20 | Silver wrench |
| Invalid repair | 190 | 1 | Slashed wrench |
| Sell | 129 | 10 | Silver dollar sign |
| Invalid sale | 149 | 1 | Slashed dollar sign |
| Force Shield | 450 | 10 | Blue force shield target (`MOUSE.SHA`) |
| Invalid Force Shield | 460 | 10 | Slashed blue force shield target (`MOUSE.SHA`) |
| Plant a charge | 309 | 10 | Charge with a blinking light (`MOUSE.SHA`) |
| Stick a bomb | 204 | 5 | Lit dynamite (`MOUSE.SHA`) |
| Remove a bomb | 369 | 15 | Wrench over dynamite (`MOUSE.SHA`) |
| Guard | 394 | 10 | Green shield (`MOUSE.SHA`) |

The sheet does not encode action names, hotspots or frame durations.
OpenYR places the arrow's authored origin at the hit point and centers
radial icons at (27,21), inferred from the 55x43 canvas geometry. Scroll
arrows instead use inward placement: horizontal hotspot 0/27/54 for
west/neutral/east, vertical hotspot 0/21/42 for north/neutral/south. This keeps
the complete 55x43 canvas inside the world viewport at its edges and corners.
Each scroll direction has one static frame. Move, Select, Enter, Deploy,
Evacuate and the three [C4 and bomb](rules.md#c4-and-crazy-ivan-1849)
actions follow the [match speed](#cursor-timing). Other animated
cursors advance every two ticks. Each icon keeps its UI size across map
zooms. Drawing never steps the simulation or consumes its RNG.

The [engineer tests](rules.md#engineer-orders) showed the gold entry
chevrons on a capturable site, the green wrench on a damaged friendly
plant and the slashed wrench at full health. The silver wrench remains
specific to the sidebar mode. The colours and silhouettes match the
decoded sheets. Exact animation cadence remains provisional.

## Observed building actions (#957)

In a local offline skirmish on The Alamo, the pointer over a selectable
building showed a green ring. With an eligible GI selected, it showed
downward chevrons. Clicking the occupied building with no units selected
added white corners and changed the cursor to folding arrows. A second
click emptied it. A selected construction vehicle showed the same arrows.
A selected empty office had the white pointer.

Window captures sampled at game resolution were compared with the local
sheet at the recorded pointer coordinates. Matches included frame 30 for
selection, 91 for entry, 111 for evacuation and 113 for deployment at
hotspot (27, 21). The sequences advanced about once every four frames
at 60 FPS. The slashed variants and the separate harvest assignment
still need direct timing comparisons. Captures stay private.

At red health, an armed GI over a neutral office or bunker saw the target
cursor. Above the boundary the same GI saw entry chevrons while a place
was available. See [damage and garrisons](rules.md#damage-and-garrisons).

In private matches with one and two places in an office (#1088), a GI
saw entry chevrons until the last arrival. A vehicle saw a selection
ring as soon as the first person entered. With both places filled, the
GI also saw the ring. At the same point on the building, the cursor
matched frame 98 with a place free, 19 when full and 113 after a click.
That click selected the office. A second click emptied it.

With eight people approaching a two-place office, the cursor matched
frame 94 before the order and during the walk, then frame 21 when full
(#1124). At a second office with one opening, a repeat click during the
walk matched frame 89. A nearby walker still saw frame 97 with one
place left and four others already approaching. OpenYR keeps the entry
cursor until the last arrival if a route is available.

With four infantry and one vehicle selected, the cursor matched frame
41 at both offices before and during the walk (#1125). All 624 bright
opaque samples matched in each of the four captures. The slashed
movement symbol accompanied a successful [group order](rules.md#infantry-and-building-entry).
OpenYR checks the commands before reporting a failed click.

A [neutral bunker](rules.md#competing-orders) showed entry chevrons
while there was room, a target when full and a pointer when selected.
A second click and D left the occupants inside (#1089).

An occupied neutral office and a player-built bunker both showed folding
arrows when a vehicle blocked the only exit (#985). After either a second
click or D, the empty office lost selection and showed a green ring.
The empty bunker retained its white corners and showed a pointer (#987).
See [voluntary evacuation](rules.md#voluntary-evacuation).

## Engineer carrier (#1217)

In a private offline skirmish, the pointer over a damaged friendly
vehicle matched green wrench frames 165, 167 and 166 before and during
the approach. At full health the best match was frame 99, the barred
cursor also used for blocked entry. Sidebar repair still uses frame 190
for an invalid target. The comparison minimised the mean absolute RGB
difference over opaque cursor pixels in a 96 by 96 crop around the
pointer. The four matches had a summed channel error of 6, 6, 6 and
4 per pixel. The client keeps the vehicle repair message on rejection.

## Cursor timing

The [speed 5 recording](rules.md#vehicle-movement-885-to-888) shows the Move cursor at a
fixed point for 3.64 seconds (#1110). Matching green pixels to frames
31 through 40 gave 57 consecutive phases. All 56 transitions advanced by
one position including wraps. The median hold between transitions was
66.6 ms, about 15 changes per second. The old two-tick hold at 60 ticks
per second took 33.3 ms.

In three more offline skirmishes, 75 Move, 51 Select, 37 Enter and 18
Deploy screenshots matched a canvas at the centred hotspot. Each match
compared bright opaque pixels at the known pointer position. Saving a
screenshot briefly stalls play. For each series, I fitted the phase
difference between successive samples modulo the cycle length, allowing
a constant delay per capture. Move and Select gave roughly 16 changes
per second at settings 4 and 5 and 12 at setting 1. Deploy at setting 1
gave about 13. These are estimates. The uninterrupted recording gives
the stronger timing reference.

The entry loop has two consecutive resting positions across its boundary
(#1111). In a separate speed 5 recording sampled at 60 Hz, the distinctive
frame 90 first appeared at sample indices 30, 69 and 107 within a 1.95 s
clip. Frame 93 appeared at 3, 42 and 80. Both repeat every 38 or 39
samples, consistent with ten positions at about four samples each.
Frames 89, 92, 95 and 98 decode to identical pixels. The eight samples of
rest immediately before each frame 90 fit the wrap from 98 to 89. Starting
at 90 dropped half that rest. Frame 99 is the separate blocked cursor.
The speed 4 screenshots also show the entry chevrons, but a single still
cannot distinguish the repeated positions.

OpenYR uses the match tick for these five actions. At 10, 15, 30 and 60
ticks per second a position lasts 1, 1, 2 and 4 ticks respectively. The
slowest preset advances once per tick. The presets do not map exactly to
every measured setting. This keeps repeated draws of a tick stable in
both the window and headless output. The lower-speed evacuation timing
uses the same folding arrows as Deploy and still needs direct measurement.
The provisional harvest cycle is unchanged.

## Input and cursor agreement

A shared resolver chooses selection or an available command. Both hover
feedback and left-click orders use it. Ownership, live entities, armed
attackers and reachable movement goals are checked. The route preview uses
the same nearest-passable goal substitution and pathfinder as simulation
movement. It ignores temporary unit occupancy; units can move or die before
an order executes. A blocked group gives no command when none can act; mixed
groups send commands only to eligible units. Previewing paths leaves the
state hash unchanged.

The [original manual](https://static.wikia.nocookie.net/cnc_gamepedia_en/images/3/3b/CCUC-RA2-pcMANOLeUS.pdf/revision/latest)
specifies left-click selection/orders and right-click cancellation. It
also describes green movement, a red slash for unavailable movement, red
targeting, the repair wrench and dollar-sign sale mode. The native input
now follows those buttons, retaining right-drag camera panning. Shift-click
toggles owned units. Ctrl+Shift gives attack-move; A remains a native shortcut.
Box dragging selects; releasing a camera drag cannot issue a world order.
A powered radar destination previews Move, Attack-move or Blocked for selected
units using the same eligibility iterator as the radar press (#565). Radar
input still accepts movement orders during keyboard pan. Empty selections,
non-target pixels, inactive radar, menus and held pointer gestures do not show
a radar order preview. The existing movement families keep their frame and
hotspot rules. This assignment describes native behavior pending an original
radar cursor comparison.

Native cursor and hover previews also follow gesture ownership (#298). A
nonzero net held-arrow direction, tracked Left/Right press, active right pan
or radar drag gives the neutral pointer and suppresses prospective target
brackets. This guard runs before placement/service feedback, including a right
press that has not crossed the pan threshold. Opposing arrows with zero net
movement keep actionable feedback; releasing the effective key restores it.
Existing attack-target brackets describe committed orders and remain visible.
No command routing, cursor frame mapping, hotspots or cadence changed.

World picking now inverts the height lift used to draw objects. Overlapping
ground diamonds choose the frontmost matching cell. Box-selection anchors
apply that lift too. Synthetic checks reproduce the old level-4 error at
all supported map scales and check the corrected cell centre.

The software cursor draws last in the shared window/headless composition,
after tooltips and selection outlines. Frame coordinates come from the same
surface-to-pixel conversion as input. The OS pointer is hidden only while
valid art is active inside the focused game surface; letterbox regions,
leave, focus loss and shutdown restore it. Focus loss clears held keys,
modifiers, drags and command modes while preserving selection. Leaving the
window cancels pointer gestures so an outside release cannot leave a stale
click to issue later. Native dialogs before/after the event loop have no
custom pointer owner.

## Checks and remaining observations

Retail tests compare every RGBA pixel of all 517 cached frames to separate
SHP/palette decoding, the 450-frame prefix to RA2, and every phase of each
used state at its final hotspot-relative coordinates. Synthetic tests cover
bad headers/dimensions/counts, truncated payloads, bad palettes, clipping,
non-finite coordinates, pointer ownership, stable clocks, invalid routes,
weapon/ownership filtering, focus reset and cancellation.

The retail cursor test uses `OPENYR_GAMEDIR` when configured (#452).
The EB1 sparse-edge cursor and click check also uses that directory (#545).
An invalid explicit path fails the check. The standard home install is optional
when the variable is unset.
A missing configured directory fails the test. With the variable unset, a
missing standard home installation skips the test.

The full #98 requirement remains open for original hotspot/cadence and
state mapping comparisons, minimap miniatures, range distinctions and
future menu/modality integration. Pointer ownership and coordinate behavior
still need physical Retina/resizing/focus exercises. No original
implementation code was used.

## Harvest feedback

Frames 90 to 98 show gold stacked downward chevrons and frame 99 shows the
same chevrons under a slash, via contact-sheet inspection of the decoded
sheet. The shared resolver in `yr-app/src/interaction.rs` now maps a
resource cell under a selected harvester to the harvest state, and the
click issues `Command::HarvestAt` with the chosen cell (#1584). The miner
must have a route to that deposit under the current sight policy. The
marker identifies its centre. Other selected units keep their move order
to the same cell. A miner gives the voice response for the mixed order.
Attack-move retains its own state. Unseen deposits give the same feedback
as ordinary ground. Ctrl+H issues `Command::Harvest` without a marker.
The cursor animation remains a provisional native assignment
pending a controlled original-game capture, in the same posture as the
other state assignments above.

## Public recording comparison

[Sven van der Plank's original Boot Camp playthrough](https://www.youtube.com/watch?v=odLVEZYu3Vk)
(June 2021) provides another observation path while local native inspection
is unavailable. A requested 13:22-21:10 section was downloaded at 1280x720,
60 recorded frames/second. Masked template matching found selection-family
frame 20 at canvas origin (726,502) in one sample and wrench-family frame
177 at (471,352) in another. Source and recording crops are in the PR proof.
These common frames are also present in YR's identical 450-frame prefix.

This supports the icon-family assignments, not exact framebuffer colors,
hotspots or timing. Video compression changes pixels. Short selection
samples held a matched phase for about six recorded frames, while the wrench
samples advanced with substantial apparent skipping/aliasing. The recording's
speed setting, frame handling and editing are not established. Applying a
single period to these clips would give conflicting rates. The controlled
[offline observations](#cursor-timing) cover a subset of actions. No source
or executable implementation was used in this comparison.

## Edge-scroll feedback

The retail contact sheet shows eight green directional arrows at frames 2-9,
clockwise from north, and eight matching slashed arrows at frames 10-17.
Both sheets contain identical pixels here. These frame assignments come from
source-art inspection; no controlled original-game scroll capture establishes
its hotspots, blocked-corner behavior or input policy yet.

When the native edge-scroll preference is enabled, the shared resolver in
`yr-app/src/camera.rs` supplies both camera motion and cursor direction.
It checks the same 12-pixel world edge zone, focus, fresh pointer movement,
ongoing match and absence of menu/keyboard/drag gestures. The sidebar has
no edge zone. Camera raster bounds and the actual composition dimensions
apply at every map zoom. If a corner has only one available axis, both the
cursor and camera use it at full cardinal speed. If neither axis can move,
the attempted direction uses its slashed arrow. Viewports larger than the
map cannot advertise movement on that axis.

The arrow takes priority over selection, attack, placement and repair/sell
feedback. Left press/release while it is shown cannot submit those commands;
right-click cancellation remains available. Interior clicks and existing
press/drag gestures keep their normal input paths. These are native policies
pending original-game calibration, rather than claims of original parity.

`OPENYR_CAMERA_INPUT_PROOF=<external-dir> cargo test -p yr-app --bin openyr
camera::tests::retail_edge_cursors -- --nocapture` exports all sixteen states
through the live compositor, plus per-frame camera/tick/hash/cursor receipts.
The same test checks actual panning and the live left-press/release handler,
all input guards and unchanged complete match bytes. Asset-free tests cover
bounds at multiple zooms and viewport sizes, directional layout, static frame
clocks and full-canvas visibility at each edge. Retail pixel checks cover
all sixteen source canvases with independent SHP/palette decoding. Exports
contain retail art and stay outside git. Physical Retina/focus exercises and
original-game comparisons remain in #98.


## Native hover previews

World select/attack cursor states also drive the native corner-bracket preview
in `yr-app/src/hover_feedback.rs`. It uses the resolved selection id or actual
attack-command target, with the same Shift-only selection routing as clicks.
No cursor frame, hotspot, cadence, parser or asset format changed. Bracket
appearance is a native policy documented in `docs/order-feedback.md`, pending
original observation. Service and placement previews remain separate work.


Selected units' current hostile attack targets also reuse the native brackets,
independently of pointer hover (`docs/order-feedback.md`). The existing sim
attack field supplies current targets, including automatic engagements. This
adds no cursor state, frame, hotspot, cadence, asset or save-format change.
Appearance and physical Retina delivery remain uncalibrated under #97/#98.

## Shift-only selection feedback

The shared world resolver receives the app's existing Shift-without-Control
selection policy (#290, #98, #97). That mode returns Select for an owned unit
and Pointer elsewhere, with no tactical commands. It cannot advertise Move,
Attack, Harvest, AttackMove or blocked movement for a click that will instead
perform additive selection. It also retains owned-unit selection when the
native A mode is armed. Ctrl+Shift and ordinary orders keep their existing
routes; repair/sell resolution runs before this selection policy.

Synthetic Sim tests compare the four ordinary tactical cursors with selection
feedback and cover 70 selection/target/attack-mode combinations, including
empty/stale/enemy selections and out-of-grid points. Complete Sim save bytes
and state hashes remain unchanged. `OPENYR_SELECTION_CURSOR_PROOF=<directory>`
exports resolver receipts; terminal proof records the states and verification.
These are resolver checks, without a complete Session, retail cursor artwork
or physical modifier delivery. Retail pixels, hotspots/cadence, original-game
modifier parity and physical Mac/Retina input remain unverified. No cursor
frame mapping, simulation or save format changes.

Asset-independent native ownership tests construct a real Session through
public setup with authored INI, map, SHP and TMP fixtures. They check 108
arrow/layout/action combinations, actual selection and queued commands,
produced structure placement, service modes, opposing arrows and right-click
ownership. Encoded Session bytes and simulation hashes stay unchanged while
ignored clicks leave queued intents intact. Optional
`OPENYR_WORLD_FEEDBACK_PROOF=<directory>` exports actual synthetic compositor
frames and cursor-kind receipts; there is no retail cursor sheet in this
fixture. It does not establish retail snapshot reconstruction, original-game
parity or physical Mac/Retina input behavior.

## Selecting a primary building (#1004)

The first click selects a friendly production building. Over that same
selected building, the next click chooses it as primary. In two offline
samples over the second yard at (1092, 605), the visible cursor matched
the existing Deploy frame 111 at hotspot (27, 21). This comparison used
opaque, non-dark pixels with a colour tolerance. It establishes a frame
and position, leaving the full animation cadence open.

In OpenYR the hover and click use the same action. A selection modifier,
attack move, service tool or existing evacuation action takes precedence.
The primary action updates the building label without a deployment message.

## Ground rally points (#1228)

In a fixed-camera offline match on The Alamo, selecting the barracks at
(62, 23) and hovering over the road at screen (1040, 477) gave two Move
samples. Frames 40 and 37 each matched every opaque, non-dark reference
pixel at hotspot (27, 21) with a summed RGB tolerance of 70. A left click
drew a yellow line towards the road. A right click cleared the selection
and the line. Selecting the same building restored the line. After another
deselection a newly trained infantryman walked to the road without a
separate move order.

Three captures showed five lit columns followed by three clear columns
on the shallow diagonal. Each lit column had two pixels of RGB (240, 248, 64)
above a black pixel. The pattern advanced between captures. OpenYR moves
it one pixel per simulation tick and projects the two centres at terrain
height. The exact phase speed and endpoint offsets remain unmeasured.

In OpenYR, select a barracks or war factory and click open ground. Each
building keeps its own destination. S clears it. A direct move or entry
order can replace a recruit's route during the reserved step. Harvesters
keep their resource orders. The vehicle and Stop rules are OpenYR choices
pending separate offline checks.

The installed-map test uses the middle exit from the [same barracks](radar.md#infantry-leaving-the-barracks).
In OpenYR the recruit appears on tick 154, reaches (63, 25) on tick 164
and stops at (71, 25) on tick 243. Reloading on tick 154 reproduces the
remaining state hashes and final save. These ticks describe OpenYR only.

## Force Shield targeting (#687)

The [Ares cursor list](https://ares-developers.github.io/Ares-docs/_downloads/MouseCursors.txt)
records Yuri's Revenge defaults for the Force Shield in `MOUSE.SHA`:
ten frames starting at 450 with a four-frame interval and centred hotspot
for valid targets, and ten frames starting at 460 with the same interval
and hotspot for refused targets.

While Force Shield targeting is active over the map, OpenYR shares the
building target check between hover and click: an owned building shows
the Force Shield cursor and everywhere else on the map shows the refused
cursor. Over the sidebar and radar the pointer stays neutral, and ending
targeting restores ordinary world cursors. Both states use hotspot
(27, 21). They borrow the 15 changes per second measured on the movement
and building cursors, which is 1, 1, 2 and 4 ticks per frame across Slow,
Normal, Fast and Very Fast. A 450-frame
RA2 `MOUSE.SHP` lacks these rows and safely falls back to the system
pointer. Direct original-game recordings of the Force Shield cursor look,
hotspot and cadence have not been compared yet.
