# SHP sprites (TS/RA2 variant)

Palette-indexed sprite sheets: cameos, buildings, infantry, animations,
overlays, theater objects (trees, wakes). Index 0 is transparent. Parser:
`crates/yr-formats/src/shp.rs`.

## Layout

All integers little-endian.

```
file header (8 bytes)
  u16 zero          always 0 (distinguishes from TD/RA1 SHP)
  u16 width         canvas width shared by every frame
  u16 height        canvas height
  u16 frame_count

frame header (24 bytes) x frame_count
  u16 x, y          frame bounding box position inside the canvas
  u16 w, h          frame bounding box size
  u32 flags         low byte = compression (below)
  u8  radar[3], pad average colour for the radar/minimap
  u32 reserved
  u32 offset        absolute file offset of pixel data; 0 = empty frame
```

Compression (low byte of `flags`):

| Value | Encoding |
|---|---|
| 0, 1 | raw: `w * h` bytes |
| 2 | per row: `u16 len` (counts itself, always `w + 2`) then `w` raw bytes |
| 3 | per row: `u16 len` (counts itself) then zero-run RLE: `00 n` = `n` transparent pixels, any other byte = literal |

Type 3 rows must contain complete zero/count pairs and enough decoded pixels
to fill their frame bounding-box width. Retail encoding permits a final
transparent run to reach exactly one pixel beyond that width; that pixel is
discarded. A literal outside the width, a run exceeding the one-pixel allowance,
a missing count or an underfilled row is rejected as `BadFrame`. Row prefixes
bound each encoded slice, so a run cannot borrow a count from the next row.
Zero-length runs remain harmless no-ops.

Cameo loading uses a top-left canvas crop (#965). The decoder applies the
same source canvas limit and validates every row, including rows outside
the crop. It writes visible pixels directly to the cropped canvas
without allocating a full frame buffer (#1024).
The cameo loader checks Cancel before allocating and between batches of
16 decoded rows, including rows outside the crop (#1052).

The #375 audit independently walked all type 3 row bytes in the 16 retail MIX
archives, including nested archives. Of 5,778,273 rows, 624,940 ended exactly at
the width and 5,153,333 ended one transparent pixel beyond it. None ended short,
had an incomplete pair or placed a literal outside the width. For example,
`expandmd01.mix/0x51d8da20`, frame 0, row 0 has width 76 and bytes
`00 33 55 27 54 56 00 16`: 51 transparent pixels, four literals and 22
transparent pixels, totaling 77. Requiring exact width would reject valid
retail artwork. Authored tests retain both endings, long runs, zero-length
runs and canvas offsets while checking malformed frame/canvas and CLI failures.

## Empirical notes (retail corpus)

`mix-dump render` preflights the complete inspection sheet before decoding its
frames (#397). Checked dimensions and a 1 GiB RGBA budget bound composition;
fallible reservation reports failure before creating or replacing an output.
Empty frame slots need no canvas decoding and retain their transparent sheet
positions, including the legal 0x0 NULL.SHP case. Authored colored/empty-frame
sheets retain exact PNG bytes. This is an inspection budget, not a format limit
or native-rendering change; current retail verification needs the install.

`mix-dump scan` over all 16 retail archives decodes every frame of 5,450 SHP
files (83,626 non-empty frames) with zero errors:

| Compression | Frames |
|---|---|
| 0 | 2,452 |
| 1 | 5,296 |
| 2 | 252 |
| 3 | 75,626 |

- **Type 2 carries a length prefix on every row**, and every one equals
  `w + 2` (the decoder enforces this; 252 frames pass). OpenRA's loader reads a
  single prefix and then contiguous rows, which only works for one-row frames.
- **0x0 canvases are legal**: `ra2.mix/CONQUER.MIX/NULL.SHP` is 56 bytes, a
  0x0 canvas with two empty frames whose reserved fields hold `0xCC` (MSVC's
  uninitialised-stack fill), so the original tool wrote frame headers straight
  from uninitialised structs.
- Cameos are 60x48 single-frame raw SHPs (`language.mix/CAMEO.MIX/HTNKICON.SHP`).
  They are localised assets, so they live in `language.mix`, not `ra2.mix`.
- Odd frame dimensions occur; frames are not padded in storage.
- `expandmd01.mix/0x65ac42bd` (360 KB) is a single-frame 632x568 SHP.
- Building SHPs store body frames first, then the same number of shadow
  frames (`GACNST.SHP`: 3 body states, normal and two damage levels, then 3
  shadows). Shadow pixels are coverage masks: draw them as translucent black,
  not via the palette. Visual check: `mix-dump render` (the cameo, the snow
  Construction Yard and the urban road templates render correctly).
- Infantry SHPs start with the 8-frame standing ("Ready") sequence, one
  frame per screen octant, **counter-clockwise from screen up**: frame 0
  faces up (back to the camera), 1 up-left, 2 left, 3 down-left, 4 down
  (facing the camera), 5 down-right, 6 right, 7 up-right. The shadow
  frames follow the body frames as for buildings (`frames / 2` offset).
  Observed on `RA2.MIX/CONQUER.MIX/GI.SHP` (`mix-dump render` with
  `UNITTEM.PAL`); used by `yr-render::sprites`.

## Infantry action sequences

`artmd.ini` was extracted from `ra2md.mix/LOCALMD.MIX/ARTMD.INI`.
The rules `E1` image resolves to `GI`, whose art section names
`GISequence`. `GGI` names `GuardianGISequence`. The sequence values are
`start,count,facing_stride[,fixed_facing]`:

| Sequence | GI | Guardian GI |
|---|---|---|
| Ready | `0,1,1` | `0,1,1` |
| Walk | `8,6,6` | `8,6,6` |
| FireUp | `164,6,6` | `204,6,6` |
| Idle1 | `56,15,0,S` | `56,15,0,S` |
| Idle2 | `71,15,0,E` | `71,15,0,E` |

Soldiers that have nothing else to do play `Cheer` once after
[the order](rules.md#guard-scatter-and-cheer-1921). It is `364,8,0,E` for the
GI. Its frame delay of 3 ticks is a choice, taken from Idle2.

The body frame is `start + facing * facing_stride + phase`, with facing
counter-clockwise from screen up as above. A zero stride selects the
same frames for every facing; the idle art already depicts the fixed
direction. The shadow is at `body_frame + total_frames / 2`.
`infantry_animation_matches_retail_sequence_canvases` in
`crates/yr-render/tests/retail.rs` compares every body/shadow coverage
pixel and every non-remap body colour against the independent SHP
canvases for both types, all facings, and every walk/fire/idle phase.
`OPENYR_ANIMATION_DUMP=<external-dir>` exports those sprites as PNGs.

The `yr-render` retail integration suite uses `OPENYR_GAMEDIR` when set and
fails if that explicit directory is absent. Without the variable it uses the
optional `~/Games/RA2YR/prefix/drive_c/Westwood/RA2` install. This applies to
the infantry action/death and building-layer source-canvas comparisons as
well as terrain and standing sprites. Run them with
`OPENYR_GAMEDIR=<install> cargo test -p yr-render --test retail`.

The live window and `--frames` share the following prototype policy:

- Each sequence holds a frame for the delay `gamemd.exe` stores at
  `0x51da41`: Walk 6 logic ticks, FireUp 3, Idle1 1, Idle2 3, Die1 3,
  Die2 1. Ready is one held frame. A zero delay does not advance.
- Actual position changes select looping Walk. A blocked or stopped
  unit returns to Ready even if it still has a movement target.
- A newly observed shot starts FireUp. It plays once, returns to Ready,
  and restarts on the next shot. Movement takes priority.
- A stationary unit plays Idle1 or Idle2 after each 90-tick stand,
  alternating the two gestures, then returns to its current Ready
  facing. That stand is not in the sequence delay table. The gesture
  frames use the delays above.
- Clocks live in `yr-app::animation`, outside the simulation hash.
  Repeated redraws without another simulation tick do not advance them.
  A match retains [infantry history](save.md#infantry-history) across
  reload. The first frame uses the restored position and action. A unit
  emerging from shroud snaps to its visible position without blending
  from a hidden cell.
- Checked arithmetic validates the complete sequence, across all eight
  facings, against the actual SHP body-frame count. Invalid or absent
  action data falls back to Ready, then a safe standing frame. The
  decoded cache is keyed by the resulting frame, not an unbounded tick.

Prone, deployed and paradrop sequences are not wired to sim states yet.
Wine side-by-side validation remains under #6.

## Ordinary infantry deaths

Retail `RULESMD.INI` documents `InfDeath` as the warhead's infantry death
selector. SA and HollowPoint use 1; HE uses 2. GISequence and
GuardianGISequence both declare `Die1=134,15,0` and `Die2=149,15,0`.
These are non-directional body ranges with corresponding shadow frames
at the normal half-sheet offset. AP uses 3; its initial generic explosion is documented in
`docs/formats/effects.md`. Flying fragments remain separate work, and the
placeholder `Die3=0,1,1` is not a supported unit-sheet death clip.

Explicit selectors 1 and 2 use these unit-sheet clips. Selectors 3, 4, 5, 6, 7, 8
and 10 use separate generic death sheets, documented in `docs/formats/effects.md`.
The fatal positive health transition emits `FatalHit` with the actual shot origin and victim
type, position, facing and owner at that hit. The app associates it with
the later `Died` event, including victims spawned or reassigned during
the tick. A later arrival against the already dead
target cannot replace the lethal weapon. Saved in-flight shots keep their
source even after the shooter dies. Unknown/legacy origins, direct destroy
commands and unsupported selectors omit this optional animation.

The clip uses the theater unit palette and the victim's house remap,
with the matching half-alpha shadow in the shared ground coverage mask.
Bodies join live objects in foundation painter order, so dying infantry
do not paint over buildings in front of them. There is no selectable
entity, health bar, occupancy or simulation timer for a death clip.
Die1 holds each frame for 3 logic ticks, so the 15-frame clip ends at
age 45. Die2 holds each frame for 1 tick and ends at age 15. Drawing never
advances the clock. Each scene caps dying actors at 256; their decoded
frames share the existing 512-entry unit cache. Loading clears deaths
along with other past transients, while later saved-projectile arrivals
can create new ones.

Sequence arithmetic validates all eight facings before selection. Infantry
sequence loading rejects zero/oversized canvases (over 256x256), odd frame
counts and sheets above 4096 frames; parser table allocations remain
bounded by source bytes. Missing, malformed and expired death data draw
nothing, including no fallback standing unit or marker. Retail tests compare
all 60 GI/Guardian GI death body/shadow frames at every held tick, all facings
and two house colours against independent canvases. App tests exercise actual
fatal shots, saved flights, source loss, expiry, repeated redraws and unchanged
sim/save bytes. `OPENYR_INFANTRY_DEATH_PROOF=<external-dir>` exports a controlled
EB1 GI/IFV sequence from the shared compositor.

This establishes retail frame layout and native routing, not original
playback parity. Original cadence, corpse persistence, death/corpse layering,
other special death selectors, death overrides and prone/deployed deaths remain
in #102. No original implementation code was consulted.

## Building layers

Retail `artmd.ini` names building attachments separately from the body.
Most sheets have a body half followed by an equal-sized shadow half.
This includes many attachments that omit `Shadow=yes`.

The oil derrick and outpost flags are exceptions (#994). In the installed urban and
temperate sheets (`CUOILD_F` and `CTOILD_F`), all 16 frames contain
coloured pixels. The snow fallback `CAOILD_F` has 32 frames. All three
use the same exclusive `LoopEnd=16`. A private skirmish on The Alamo
showed a yellow flag both before and after taking a blue derrick.
The shed roof changed from blue to yellow. The renderer
uses the full sheet only for an animated layer with shadows off and an
explicit loop end equal to the total frame count. Other layers keep
the half-sheet bound. The urban test checks the opaque pixel count on
each frame, the unchanged flag colour, the shed tint and the wrap to zero.
The temperate test checks all 16 frames against both flag sheets and
checks that the outpost still draws its idle arm above the flag.

The following was checked against `ra2.mix/GENERIC.MIX` and
`ra2md.mix/LOCALMD.MIX/ARTMD.INI`, using independent body/shadow pixel
comparisons in `building_layers_match_retail_canvases`:

| Building attachment | Normal body range | Damaged body range | Shadow requested |
|---|---|---|---|
| `GACNST_A` | 0..3 | 3..6 | no |
| `GACNST_B` (production) | 0..20 | 20..40 | normal only |
| `GAPOWR_A` | 0..8 | 8..16 | no |
| `GAPILE_A` | 0..15 | 16..31 | yes |
| `GAWEAP_A` | 0..15 | 16..29 | no |
| `GAWEAP_B` | 0..5 | 0..5 | no |
| `GAREFNL1`, `L2`, `L3` | 0..3 | normal fallback | no |
| `GAREFNOR` (unloading) | 0..19 | normal fallback | no |

Ranges use an exclusive end, matching the retail `LoopStart`/`LoopEnd`
boundaries in the shared sheets. Some sheets leave an unused boundary
frame. Damaged sections redirect `Image=` back to the normal sheet.
`ActiveAnimFour=GAREFNL4` is present in the INI, but none of its theater,
generic or plain SHPs resolve in this install; it is safely skipped.

`GAREFN` names `SpecialAnim=GAREFNOR`. The generic `GGREFNOR.SHP`
resolves from `RA2.MIX/GENERIC.MIX`; its header is a 210x196 canvas
with 40 frames (20 body, 20 shadow). The retail art section specifies
`LoopStart=0`, `LoopEnd=19`, `LoopCount=1`, `Rate=200`, and no shadow.
The same independent canvas test checks all 19 selected unloading frames,
including normal-art fallback when the refinery is damaged. The retail EB1
harvester test checks that the overlay stays active throughout unloading.
The delivery event clears the unloading state.

`BibShape=GAREFNBB` and `GAWEAPBB` resolve to generic sheets with four
frames: normal/damaged bodies followed by their shadows. All the above
attachments share their parent's anchor. Filename lookup uses the
theater variant, generic `G`, then the plain image name.

### Building canvas position (#1021)

At native scale the centre of a building's canvas sits at the top
vertex of its first foundation tile, 15 pixels above that tile's centre.
The map renderer already projects the vertex. The live sprite bank takes
the tile centre and applies `(0,-15)`. The same rule covers construction,
body, bib and shadow frames. Add attachment `X`/`Y` and occupied window
offsets to that point in native pixels. The full footprint still controls
clearance and draw order.

For the offline comparison, align the terrain first, then find the canvas
position using visible body pixels. The top of the green placement preview
gives a second check on rectangular sites. These are screen pixels at 1x.

| Sample | Foundation | First tile centre | Canvas centre |
| --- | --- | --- | --- |
| West office | 3x3 | (372,290) | (372,275) |
| East office | 3x3 | (912,290) | (912,275) |
| Barracks | 3x2 | (1062,460) | (1062,445) |
| War factory | 5x3 | (582,520) | (582,505) |
| Deployed yard | 4x4 | (1014,285) | (1014,270) |

The two offices are on a private test map. The other samples are from
The Alamo. See [yard placement](skirmish-setup.md#yard-placement-1026)
for the vehicle reference point.

### Building playback

The window and `--frames` now use the same building presentation policy:

- Body and bib frame 0 at normal health, frame 1 at half health or below.
  This threshold matches the retail `ConditionYellow=50%` value. If frame 1
  cannot decode, the affected layer uses frame 0 and its corresponding shadow.
  A building uses the map marker if neither body frame can decode.
- The renderer supports up to four active attachments, two idle attachments
  and one production attachment. Each selects its own damaged variant.
  If that variant is missing or its frame fails to decode, use the normal
  attachment at its own phase. A completed one-shot clip stays hidden.
- `LoopStart` (or `Start` when absent) through exclusive `LoopEnd`.
  Missing ends use the actual body count. Invalid, empty, overflowing or
  out-of-body ranges are skipped, preserving the rest of the building.
- A positive ARTMD `Rate` holds each frame for
  `max(1, floor(900 / Rate))` simulation ticks. Missing `Rate` holds
  for one tick. Looping layers wrap within their frame ranges.
- Construction yards play one production clip on accepted placement.
  Other factories use whole ticks of queue progress at the owner's
  production host for that role. A credit stall freezes those frames.
- Refinery `SpecialAnim` starts at elapsed tick zero of an actual
  harvester unloading operation. It plays once through the exclusive end,
  then disappears; it never loops while the unloading timer finishes.
  Cargo delivery, refinery loss or movement away stops the overlay.
  The first active harvester in id order supplies the presentation clock.
  This clock is derived from saved sim state, so loading mid-unload
  resumes the correct phase without a separate presentation snapshot.
- Explicit `ActiveAnim*Powered=yes` or `IdleAnim*Powered=yes` gates a clock on its
  owner's power balance. Missing flags leave the attachment running.
- Bibs draw on the ground before all live bodies. Body and attachment
  shadow masks are unioned on the ground, darkening each covered pixel
  once before any live body is painted. Shadows never paint over a
  neighbouring live building's body.
- Foundation bounds establish painter dependencies along both map
  axes. A large building stays behind objects beyond its east or south
  edge even when its front-cell diagonal exceeds theirs. Unconstrained
  objects, overlaps and cycles use stable diagonal order.
- Decoded layers are cached separately by file, frame, remap, shadow
  flag and anchor. Overlay combinations and elapsed ticks are not keys.

`OPENYR_BUILDING_DUMP=<external-dir>` exports normal/damaged composites
for five Allied base types at ticks 0 through 23 from the retail test.
These contain retail artwork and must stay outside git.

## Idle building layers (#959)

The installed rules resolve 13 building types with `IdleAnim` in
`ARTMD.INI`. The grinder also has `IdleAnimTwo`. Twelve entries specify
a damaged variant. Some are single poses, including the Soviet and Yuri
construction yard cranes. Their separate active layers keep moving.

The renderer draws active layers first. Both idle slots appear when
there is no production or unloading clip. A yard waiting for placement
remains idle. Other factories retain their work animation on a stall.
When work finishes, ordinary idle loops resume at the world tick.
Power-dependent layers resume on the building clock below.

The installed industrial plant uses `NAINDP_A` frames 0 to 11 at rate
450. The service depot uses `NADEPT_B` frames 0 to 8 at rate 220. Their
normal loops last 24 and 36 ticks. On EB1 both return to the initial
frames after 72 ticks. The renderer test checks 209 samples against
the installed SHP canvases, including both health states and the first
frame after wrap. The original game's exact restart phase and sorting
of overlapping attachments still need comparison under #6.

## Yard placement animation (#1210)

In an offline Allied skirmish on The Alamo, I ordered a barracks,
waited for Ready and clicked a valid site. I compared the yard at
(1014, 270) in the 1512x983 captures with the installed body and
attachment canvases. The trial used a local map override for build
time and cost so the payment phase could be sampled separately.

All 34 samples around the order and payment, plus the Ready preview,
matched the idle crane. The first two samples of the placement series
still showed the preview. Samples 3 to 19 showed the moving attachment,
including poses 1, 6, 13 and 18 in that order. Samples 20 to 37 had
returned to idle. The active layer kept cycling. These observations
establish the trigger and one pass. Capture intervals varied, so the
per-frame delay still needs calibration under #6.

OpenYR starts at age zero on a successful Structures or Defences
placement. Each yard keeps its own clock. A second placement by that
yard restarts the clip. The motion stays at its original yard if the
player changes the primary factory. Deploying a vehicle starts only
the new building's buildup.

The installed clips use rate 200 and a loop count of one. At four
ticks per frame, the exclusive end gives the following durations.
The damaged Allied clip omits the shadow flag. The other five include it.

| Yard | Intact frames | Ticks | Damaged frames | Ticks |
|---|---|---|---|---|
| Allied | 0 to 19 | 80 | 20 to 39 | 80 |
| Soviet | 0 to 20 | 84 | 22 to 41 | 80 |
| Yuri | 0 to 17 | 72 | 19 to 35 | 68 |

The timing and artwork for the other two yards follow the installed
definitions. The offline observation covers the intact Allied yard.
See [saved placement clocks](save.md#yard-placement-clocks-1210).

## Powered building loops (#1095)

An active or idle layer with an explicit `Powered=yes` suffix uses a
clock for that building. Other layers keep the world tick. Production
and unloading retain their separate work clocks.

When the owner can cover demand, the clock advances by one per simulation
tick. During an outage it holds the last pose, including any part of the
frame delay already spent. A building first seen without power starts at
zero. Each owner has a separate balance. Rendering, pausing or loading
a save does not advance the clock. See [saved clocks](save.md#powered-building-clocks-1095).

The authored dial holds each frame for two ticks. It shows frame 4 on
tick 8, holds it through the shortage on ticks 9 to 19 and reaches frame
5 on tick 21. At tick 20 the first powered step finishes the second tick
of frame 4. An independent lamp keeps blinking throughout.

The installed `NAPSYA` and `YAPSYT` active layers have 13 and 26 distinct
poses. The test compares both against the uninterrupted sequence with
the unpowered steps removed. This is an OpenYR timing rule. The original
game's response to an outage still needs observation.

## Construction after placement (#1003)

On The Alamo at the slowest speed, the vehicle turned first. The
platform then appeared and the roof rose before the completed building
started its normal loop. The comparison aligned the completed buildings
and measured brightness differences across the centre of each yard,
excluding the label and cursor. These were the closest body frames in
the private captures.

| Yard | Matched zero-based frames | Seconds after first partial sample |
| --- | --- | --- |
| Allied | 1, 10, 20 | 0, 0.95, 2.03 |
| Soviet | 5, 12, 19 | 0, 0.76, 1.53 |
| Yuri | 4, 11, 18 | 0, 0.78, 1.57 |

All three reached the completed state roughly three seconds after the
first partial sample. This supports one frame per tick at ten ticks per
second for all three. The screenshots do not establish the exact tick
of placement, a queue delay or a rule for turning.

The installed art section names the sheet in `Buildup`. The first half
contains body frames and the second half contains the paired shadows.
All six theatres produced the same counts. Yuri uses `YGCNSTMK` outside
snow and `YACNSTMK` on snow. With `BuildupTime=.06`, OpenYR budgets 54
ticks (900 per rules minute), divides by the total SHP count, rounds
down and gives each body frame at least one tick. Dividing by the body
count alone would hold each Yuri frame twice as long as observed. The
formula for other rule values and shorter sheets remains an estimate.

| Yard | SHP frames | Body frames | Ticks per frame | First normal tick if placed on tick 9 |
| --- | ---: | ---: | ---: | ---: |
| Allied | 58 | 29 | 1 | 38 |
| Soviet | 62 | 31 | 1 | 40 |
| Yuri | 54 | 27 | 1 | 36 |

An accepted placement starts frame zero for that building, including
structures placed from the sidebar. The construction frame replaces the
finished body, bib and attachments. A missing sheet or unreadable frame
uses the normal layers. The first tick after the last frame resumes the
current health and work state. Map buildings and prebuilt bases start
complete. Production and sight still follow the simulation.

## Factory shells and vehicle exits

`UnderDoorAnim`, `UnderRoofDoorAnim`, `RoofDeployingAnim` and
`DeployingAnim` also supply pieces of the idle factory. Omitting these
sheets loses panel and damaged-state pixels. The base sheet already
contains most of the closed factory. Individual retail sheet renders show
a lower shell, roof interior, raised side and closed roof. OpenYR draws
them in that order after the base body and before active attachments.
A departing vehicle passes under the roof. During that drive OpenYR
draws the lower shell after the raised side to expose the entrance.

All twelve shell sheets below have four frames: normal body, damaged
body, then two shadow masks. Canvas sizes are 266x224 for Allied,
282x224 for Soviet and 272x242 for Yuri. The attachment sections
do not request shadows. This was checked by parsing the actual SHP headers
and comparing every selected body pixel and anchor in
`building_layers_match_retail_canvases`, at ticks 0, 17 and `u64::MAX`,
including low power and an active production queue.

| Factory | Lower shell | Roof interior | Raised side | Closed roof |
|---|---|---|---|---|
| Allied | `GGWEAP_1` | `GGWEAP_4` | `GGWEAP_3` | `GGWEAP_2` |
| Soviet | `NGWEAP_1` | `NGWEAP_3` | `NGWEAP_4` | `NGWEAP_2` |
| Yuri | `YGWEAP_1` | `YGWEAP_4` | `YGWEAP_3` | `YGWEAP_2` |

Allied and Soviet files resolve from `RA2.MIX/GENERIC.MIX`; Yuri files
resolve from `RA2MD.MIX/GENERMD.MIX`. These static states cannot use the
animation ranges blindly. In retail `artmd.ini`, `GAWEAP_3` and
`GAWEAP_4` claim `LoopEnd=9`, and their damaged sections claim
`LoopStart=10`, `LoopEnd=19`, despite having only two body frames.
Static body, bib and shell layers therefore use the actual body count
and health state. Animated attachments still require a valid bounded
loop range. `Image=` redirects and per-attachment offsets still apply.

Allied and Yuri omit explicit damaged attachment keys; their shell
sheets still contain the damaged body at frame 1. Soviet keys redirect
to the shared sheets explicitly. `OPENYR_BUILDING_DUMP` also writes
`GAWEAP-<health>-<tick>-before.png` by omitting just the four new layers
at the same tick, health and remap for comparison with the fixed output.

### Driving through the arch

In an offline Allied skirmish on The Alamo I held the camera still and
slowed the tank to Speed 2. With the factory's top vertex at (1044,375),
the tank stopped at (1164,480). On a 60x30 grid that is the centre of
cell (5,1) relative to the factory. The last part of the approach followed
positive map X. Relative to the stopped hull I measured offsets of
(-40,-21), (-30,-16), (-20,-10), (-8,-4) and (0,0) pixels. The old exit
at (2,3) put the centre at (1014,465), on the other side of the factory.

I compared nine captures of the ramp against the last empty frame.
The first 119 changed pixels in that region all overlapped opaque parts
of both `GGWEAP_1` and `GGWEAP_3`. None of the nine samples changed
an opaque pixel of `GGWEAP_2` by more than 32 in any colour channel.
OpenYR keeps that arch and later attachments above the hull for both
drawing and picking. A missing arch leaves the normal unit visible.

The Soviet `NGWEAP_1` canvas includes the open right door and inner floor.
`NGWEAP_4` includes the closed panel. Drawing the latter last left a vehicle
crossing that panel at ticks 12 and 21. The same check on `YGWEAP_1`
and `YGWEAP_3` showed an open entrance and a shutter. The Allied layout
has no comparable shutter. OpenYR moves `UnderDoorAnim` above
`RoofDeployingAnim` until the vehicle reaches its landing cell. This
selects the open and closed states without inferring intermediate frames.
The body comparisons cover both health states and the return to idle
on all three sides (#1214).

A second Allied run at Speed 5 left four vehicles at (5,0), (5,2), (5,1)
and (6,1). These are resting places. The trial did not establish which
vehicle moved forward, the lane selection rule or the hidden starting
point. All three installed war factories have a 5x3 foundation and
`ExitCoord=512,256,0`. OpenYR starts tracked vehicles at (2,1), drives
straight to (4,1) and turns there for the reserved lane. A single free
lane consumes no random draw. A blocked queue can ask an idle friendly
vehicle in the centre to move one cell forward. Otherwise paid work waits.

The Soviet and Yuri routes use the same layout. Independent trials on
those sides, exact timing, moving panels and per-overlay `ZAdjust` and
`YSort` depth remain open under #6. The new ordering applies to live
objects.

The retail EB1 economy test starts the existing harvester with the same
`Harvest` command as the native Ctrl+H shortcut (formerly H). Unloading starts at tick 623, pays 500
credits at tick 654, and pays another 500 at tick 1399. Setting
`OPENYR_REFINERY_SAVE=<external-file>` when running
`eb1_harvester_delivers_to_retail_refinery_with_working_animation` saves
the tick-623 state for `openyr --load <file> --frames <external-dir>
623 630 640 654 --passive`. All captures stay outside git.

## Sources

- XCC Utilities `shp_ts_file` (Olaf van der Spek) and ModEnc "SHP (TS)".
- OpenRA `ShpTSLoader.cs` (GPL-3.0), used as a cross-check only.
- Verified against retail data as above.

## Pre-placed building idle layers (#341)

The match background uses `render_map_background`, leaving reconstructable
SHP building structures for live composition. Unsupported static art remains
baked; the same body/layer loader controls exclusion and live capability. Ordinary `render_map` inspection and chooser
previews retain their static object image. Neutral map structures now use the
same body, bib, active layers, damage state, shadows and foundation ordering as
other live buildings. Active clips already read absolute simulation ticks while
production is idle; this fix removes the static-background exception. It does
not invent clips for a building without an authored active attachment.

The SpriteBank retains the original map house colour by building type and cell,
because Session intentionally collapses pre-placed map structures to a neutral
simulation owner. This lookup is presentation-only, reconstructed from the map;
no house metadata or animation state is added to simulation or save fields.
Neutral units remain static as before. Missing or malformed optional active
layers are skipped while valid body/attachments remain visible.

Authored tests compare match background and complete preview at identical map
bounds, original-house versus generic-neutral remap, and two actual shared
compositions at three layouts with no production. Idle pixels advance while
composition preserves complete Session bytes/hash, selection and pending orders.
Destroying the building leaves no stale baked body. Set
`OPENYR_BUILDING_IDLE_PROOF` with `cargo test -p yr-app --bin openyr
building_idle -- --nocapture` to export the authored frames and state receipts.
These fixtures are not retail/original captures. Original cadence, layer depth,
retail reconstruction and physical Mac/Retina checks remain open under #6.

## Static map unit standing frames (#350)

Static vehicle/infantry/aircraft SHP jobs now use the same projected heading and
standing/Ready selection as live SpriteBank images. Sequence loading and bounds
checks are shared; absent/invalid Ready uses the existing facing fallback and
an unavailable body frame falls back to zero. Its shadow follows that resolved
body frame, never the rejected index. Buildings and nonunit map layers retain
their paths. Authored directional frames, a nonzero Ready start and shadow
masks verify agreement. This is native consistency, not original direction or
cadence calibration. Supported map-unit bodies now use the live lifetime and
original-house path in #351, described in `map.md`; unsupported art stays static.

## Decoded building-layer storage (#411)

Building frames were previously cached indefinitely by filename, frame,
shadow flag, house remap and anchor offset. A 600-frame authored working
overlay exceeded 512 retained entries at tick 510; further phases and colors
continued growing the cache. This is a native storage defect, not evidence
about the original engine's cache implementation or animation timing.

The live building cache now retains at most 512 entries and 128 MiB of RGBA
vector capacity. Failed decodes count toward the entry limit. FIFO eviction
skips layers already resolved for the current building request, so loading a
new layer cannot evict that request's base or earlier layers. Requests resolve
the base first, followed by shells, active, production and unloading layers,
then the bib. The returned bib still draws below bodies as before; insertion
priority does not change draw order. If a modded building's simultaneous
working set exceeds the budget, later optional layers are omitted and retried
on future requests. Budget rejection is not cached as a decode failure.

The byte limit covers retained decoded building RGBA allocations, not total
process memory, parsed art, other caches or transient decoding. Existing SHP
canvas limits still apply before decoding. Eviction reconstructs frames from
the same source bytes, selected phase and remap; it adds no simulation fields,
RNG calls, save metadata or clocks.

Authored regressions exercise 1,200 phase/color requests, entry and byte
pressure, negative entries, protected working sets, optional-layer retry and
exact body/shadow/anchor reconstruction. A retail check churns 600 Construction
Yard colors and compares 24 complete factory/refinery/yard requests before and
after eviction, including damaged, powered, production and unloading states.
The existing independent retail SHP-canvas comparisons remain in place.

```sh
cargo test -p yr-render cache -- --nocapture
cargo test -p yr-render --test retail building_layers_match_retail_canvases
```

Set `OPENYR_BUILDING_CACHE_PROOF` for the retail cache test to export matching
cold/rebuilt factory layer PNGs outside git. These source-pixel comparisons do
not establish original animation cadence, per-overlay depth or physical Mac
display calibration, which remain in #6.


## Building definition history (#436)

The separate building-definition map previously retained every requested type
name, including unresolved names, for the lifetime of the SpriteBank. An
authored 300-type fixture reproduced 129 retained definitions at type 128,
independently of the bounded decoded-layer history above.

Definition history now retains at most 128 positive or negative records.
Case-normalised hits keep their FIFO position; inserting a new name evicts
the oldest record. Eviction drops only parsed layer references. Existing
decoded sprites remain independently budgeted, and a later request resolves
the same definition from the SpriteBank's immutable rules, art and assets.
This is an entry-count limit on definition history, not a byte limit on names,
source INIs, all parsed data or total process memory.

Authored checks cycle 300 valid types and 300 missing names, then reconstruct
normal/damaged, production, unloading and unpowered layers after clearing
decoded history too. A native composition test evicts definitions between
same-tick redraws at three layouts and two idle phases, preserving complete
pixels, Session bytes/hash, selection and pending orders. The retail cache
test also evicts all initial definitions through 300 missing names before its
24 complete layer comparisons and optional cold/rebuilt PNG export. Existing
independent retail source-canvas checks remain unchanged. No simulation or
save fields, RNG calls or animation clocks are added. Original cache behaviour,
animation cadence and per-overlay depth remain uncalibrated.

```sh
cargo test -p yr-render --lib building_definition_history -- --nocapture
cargo test -p yr-render --lib retail_building_cache_churn -- --nocapture
cargo test -p yr-app --bin openyr building_idle -- --nocapture
```

## Decoded unit history byte budget

The unit history already limited decoded sprites to 512 entries, but did not
limit their combined RGBA allocation (#413). An authored valid SHP with a 2x2
body/shadow on a sparse 1024x1024 canvas retained 138,412,032 bytes after 33
remaps on unchanged code. The parser's 4096x4096 canvas limit alone permits
64 MiB per decoded RGBA sprite, so entry count is insufficient as a memory
budget. The experiment did not allocate the theoretical 32 GiB maximum.

Unit sprites now use the same bounded cache implementation as building layers,
with a separate 512-entry and 128 MiB retained-capacity budget. FIFO eviction
removes as many old entries as needed before insertion. Reads do not reorder
history, failed decodes consume entries but no RGBA bytes, and resolved pose/
frame/remap keys retain their existing meaning. Units request one sprite at a
time, so they do not protect an earlier working set as building layers do.
Valid decoded SHP and voxel sprites fit individually within the budget. An
impossible over-budget entry would be omitted and retried without discarding
neighboring entries or caching a permanent decode failure.

The limit counts `Vec::capacity()`, including retained spare allocation. It
bounds decoded unit history, not the whole process, parsed voxel models,
other caches, or transient decoding. Building history retains its own budget
and current-layer protection. No format limits, palette/shadow pixels,
infantry cadence, voxel poses, simulation state or save fields change.

The sparse-canvas regression now retains at most 134,217,728 bytes across 34
remaps. Authored eight-facing ready/walk/fire/idle cases preserve exact body,
shadow, remap and anchor data under a 48-byte test budget; 600 missing-art
requests remain entry-bounded and valid art reconstructs afterwards. A retail
144-request cohort covers E1, GGI, Engineer, Grizzly, Harvester and Black Hawk
at all eight facings and multiple action/pose clocks. Two passes under a
59,408-byte test budget peak at eight entries and 58,656 RGBA bytes; every
cold/rebuilt sprite matches exactly. The existing rotor/source-pixel and
building working-set checks remain in the same suite:

```sh
cargo test -p yr-render cache -- --nocapture
```

`OPENYR_UNIT_CACHE_PROOF` exports six matching cold/rebuilt PNG pairs from the
retail cohort. These contain retail artwork and must stay outside Git.
This verifies native reconstruction, not original-game cache policy or
physical macOS/Retina input.

## Shared live sprite clipping (#426)

Decoded canvases keep their existing limits and pixels. The window/headless
blitter now clips scaled destination iteration before sampling bodies, effects
and unioned shadows, retaining offsets from the original rounded anchor. Fully
offscreen sprites return immediately, and work per pass is bounded by viewport
area. Nonfinite transforms draw nothing. This changes native raster cost, not
SHP acceptance, playback timing or layer depth. Authored oracle checks and
isolated probe results are in `../sprite-raster-performance.md`.

## Mobile selection and health (#907)

The installed `SELECT.SHP` has eight frames on a 75 by 64 canvas.
Frames 2 and 3 each have a four-row outline in index 12, a transparent
middle and two lower corners in index 15. The small bounding box starts at
(29, 5) and measures 18 by 35. The wide box starts at (18, 4) and measures
36 by 40. This leaves 16 or 34 pixels inside the upper outline.

On the 16 by 16 `PIPS.SHP` canvas, frames 16 through 19 each have a
2 by 2 box at (7, 6). The four boxes read as green, yellow, red and black
through `PALETTE.PAL`. Eight or seventeen boxes fill the corresponding
outline exactly. The installed `[AudioVisual]` condition values agree
with the existing 50 and 25 percent thresholds. The retail selection test
checks the outline and corners against the full source canvases and all
four pixels of each pip against the palette.

### Mobile health on the field (#1127, #1128)

I followed one infantry unit and one transport through hover, click,
pointer leave and deselection in a private offline skirmish. With the
pointer over a healthy unit, 32 pixels changed inside the small strip
and 68 inside the wide one. Clicking added 40 or 76 white border pixels.
The border stayed after the pointer left and disappeared on a right click.
A box selection gave the same outline. The lower corners were absent.

Two more matches used neutral infantry and buses on level ground. Damage
alone left both strips hidden. The table counts two-pixel-wide coloured
places in the first row. The health column is the input to the map.

| Map health out of 256 | Infantry out of 8 | Bus out of 17 | Colour |
| ---: | ---: | ---: | --- |
| 3 | 1 | 1 | Red |
| 48 | 1 | 3 | Red |
| 108 | 3 | 7 | Yellow |
| 156 | 4 | 10 | Green |
| 239 | 7 | 15 | Green |
| 256 | 8 | 17 | Green |

OpenYR rounds the filled count down, with at least one for positive
health. On hover the rest stays transparent. Selection fills the remaining
places with alternating black and grey columns. The small strip begins
with black, the wide strip with grey. The offline grey was (56,56,56),
which matches palette entry 141. The outline uses the light colour of
the lower marks. The offline white was (248,252,248) after display
quantisation. OpenYR keeps the full palette precision.

I checked the strip against the infantry body independently of the tile
centre. For each candidate standing, walking and idle frame, I compared
the colours of visible body pixels sharing the same source index. In six
unobscured frames from the [barracks trials](radar.md#infantry-leaving-the-barracks)
all repeated samples agreed at the same offset. The small outline starts
eight pixels left and 27 above the body anchor at 1x. Its first coloured
row is 26 pixels above the anchor. One standing frame, for example,
matched 177 of 177 repeated samples. This fixes the four-pixel gap above
the head without changing the walking route.

The wide outline retains the estimated offset of 18 pixels left and 32
above the ground anchor. Aircraft use the wide strip and were not in the
trial. The bottom edge moves with zoom while the strip stays four pixels
high. Missing or incompatible sheets keep the native fallback.
Buildings have a [separate strip](#building-health-strips-1028).

### Recovery indicators (#1143)

I compared the nontransparent pixels of `PIPS.SHP` against private
offline captures at RGB565 precision. Offsets run from the top left
of the health outline to the top left of the stored frame rectangle.

| Site | Frame | Offset | Matched pixels |
| --- | --- | --- | --- |
| Hospital | 13 | (+18, -2) | 48 of 48 |
| Machine shop | 20 | (+32, -2) | 60 of 60 |

The cross followed the pointer onto an unselected engineer, disappeared
on pointer exit and returned on selection. Two selected vehicles had
the same spanner offset. One spanner disappeared in an intermediate
capture. OpenYR draws a steady symbol on the local player's visible
health strips, including at full health. Flash timing remains open.

### Vehicle passenger indicators (#1102)

In two private offline skirmishes the FV showed one small square and the
HTK showed five. The first square started one pixel left and 35 pixels
below the top left of the wide health outline. A second position after
moving the HTK gave the same offset. Each square covers four by four
pixels. Its black border surrounds a two by two centre. Empty centres
show the scene underneath. Occupied places filled from the left in red
for both infantry types tested.

OpenYR draws the boxes with the active health colours and shades each
occupied centre separately. Across 12 samples, the RGB565 comparison
matched all 724 painted pixels. It excluded open centres and everything
outside the row. The comparison used the health outline as the reference
point. The absolute vehicle anchor remains unverified. Keeping the boxes
at fixed pixel size across zoom levels and wrapping after nine places are
OpenYR choices. Buildings use the taller occupant icons described below.

## Building status (#957)

The occupied office in a private skirmish recording had a green sloping
health bar along its upper left edge. White corners appeared on selection.
A GI filled the first blue person icon along the lower left edge. The other
places stayed black. The hover label used the localised building name.

On the installed 16 by 16 `PIPS.SHP` sheet, frames 6 to 12 show empty,
green, yellow, white, red, blue and purple people through `PALETTE.PAL`.
An empty place stays black until someone arrives. OpenYR uses a plain
mark for an unavailable icon.

### Occupant row (#1139, #1140)

In an offline skirmish the office's left ground corner was at (283,320)
and its first empty figure started at (286,312). A bunker at (493,635)
started at (496,627). Locate the left corner as for the
[health strip](#building-health-strips-1028), omitting the roof lift.
Place the 16x16 canvas two pixels left and nine up from that corner.
Advance four right and two down per place. The later icon covers the
earlier one. Keep the canvas origin when the icon shape changes.

Three trials sent two GIs to the same two-place office. Only the
infantry section changed between maps.

| Map settings | Filled frame | First visible box relative to the corner |
| --- | --- | --- |
| No `[E1]` section | 11, blue figure | (+3,-8) |
| `[E1]` with `Sight=18` | 1, short green mark | (+1,-4) |
| Same sight plus `OccupyPip=PersonBlue` | 11, blue figure | (+3,-8) |

OpenYR applies this reset to an infantry section that omits `OccupyPip`.
It leaves the merged simulation rules alone. The comparison covered
18 unobscured rows with two, five or ten places. After RGB565 conversion
all 4,437 visible icon pixels matched, including empty places and red
and purple figures. The count excludes the rest of the scene. Zoom,
wrapping and the fallback marks are OpenYR choices.

### Building pointer targets (#1068)

OpenYR records the frontmost building or
[unit](../window-input.md#unit-pixels-and-moving-targets) at each visible
body pixel. Opaque and blended body layers count. Ground shadows, clear
corners and the ground apron add no target. A neutral roof can extend
onto explored ground before its foundation is discovered. That roof
grants no interaction.

Hover, click and service orders resolve a painted building ID through a
currently visible foundation cell. Ground picking covers missing art and
the rest of the foundation. Panning, zooming or resizing invalidates the
previous projection. This information stays out of the simulation and saves.

In the authored house test the trim sits 17 pixels above the centre of
the foundation at (19, 18). A ground lookup there reaches (18, 17).
The same pixel now supports selection, entry and evacuation. On EB1 the
sale preview and click reach the same power plant 60 native pixels above
its centre at 0.5x, 1x and 2x. These tests describe OpenYR's input policy.

### Building health strips (#1028)

An offline comparison used three completed yards on The Alamo, a yard
under the pointer, a barracks, a war factory and damaged buildings on
private maps. The 10x7 boxes in `PIPS.SHP` start at (3,5) on the 16x16
canvas. Frames 0, 1, 2 and 4 are empty, green, yellow and red. After
applying `PALETTE.PAL` and truncating to RGB565, all 7,945 visible icon
pixels across 15 captures matched. This count excludes the selection
corners, background and other overlays.

Start at the [first tile vertex](#building-canvas-position-1021). Raise
the top corner 15 pixels per art `Height` level. Move 30 pixels left
and 15 down per tile of foundation depth to find the left corner. The
first icon box starts two pixels to the right and one pixel above that
corner. Subsequent boxes move four pixels right and two up. Draw the
highest icon first. Overlap leaves the lowest icon fully visible.

| Sample | Height | Footprint | Filled / total | Colour |
| --- | --- | --- | --- | --- |
| Allied and Yuri yards | 4 | 4x4 | 30 / 30 | Green |
| Soviet yard | 6 | 4x4 | 30 / 30 | Green |
| War factory | 4 | 5x3 | 22 / 22 | Green |
| Barracks | 4 | 3x2 | 15 / 15 | Green |
| Office at 64/256 | 6 | 3x3 | 5 / 22 | Red |
| Office at 65/256 | 6 | 3x3 | 5 / 22 | Yellow |
| Bunker at 128/256 | 3 | 2x2 | 7 / 15 | Yellow |

The filled slots start at the high end. Divide the projected horizontal
span by four and round down. Multiply by the health fraction and round
down again. OpenYR keeps one filled slot for a surviving building and
uses the session's red threshold. The yellow boundary is half health.
It keeps icons at native resolution and bounds the number of slots
to 1 through 256. Those bounds, zoom and the plain fallback steps are
native choices. The 1x selection corners span about a quarter of each
edge. Tooltip placement remains approximate.

## Occupied buildings (#961)

In a private offline skirmish on The Alamo, the office at the same screen
position changed windows and trim on the first GI's arrival. Comparing
the visible pixels with the installed `CUTEXS07.SHP` canvases gave body
frame 0 before entry, 2 inside and 0 again on exit. Frame 2 contains 2,085
pixels in palette indices 16 to 31. They take the occupant's team colour.
The structure keeps its map owner.

Of the 164 building types with `CanBeOccupied=yes` and positive capacity,
18 have three bodies and 146 have four in the installed New Urban sheets.
The second half contains the corresponding shadows. Of the four-body
types, 145 enable `LeaveRubble`. Their fourth frame shows rubble.
The remaining type, `NABNKR`, has a damaged occupied body at index 3.

In Snow, `CARUS02G` has four bodies including rubble but omits that
flag. `CASTL01` enables it but only has three bodies. All 163 civilian
types have `TechLevel=-1`. The bunker has `TechLevel=1`. OpenYR uses body
2 while occupied, reserving body 3 for damaged buildable hosts with a
fourth frame and no rubble flag.
Unreadable occupied frames fall back to the ordinary health frames.
The empty civilian exterior changes at red health. The bunker switches
to its damaged artwork at half health and can keep an occupant in the
red band. See [damage and garrisons](rules.md#damage-and-garrisons).

The art file also names an `ActiveAnimGarrisoned` layer for `CAWASH19`.
The installed rules exclude that building from ordinary entry. An
authored fixture exercises the alternate layer. The retail renderer test
`garrison_uses_the_occupied_body_team_pixels_and_matching_shadow` checks
the office, hotel, farm and bunker against their paired shadow masks.

### Civilian rubble (#1093)

A pre-placed civilian host with `LeaveRubble=yes` and four body frames
uses frame 3 after destruction. On The Alamo, the office at (70, 37)
has 5,911 opaque pixels in that frame. Its paired mask at frame 7 adds
243 shadow pixels outside the body. The renderer test checks the alpha
of every pixel. A missing or unreadable body leaves the ground clear.
Buildable bunkers keep frame 3 for their damaged occupied exterior.

The session remembers the original IDs and foundations of neutral
civilian hosts that cannot be captured. These buildings cannot be sold
or packed. If the ID is gone, the renderer checks that every foundation
cell is clear and visible under the current fog policy. A replacement
hides the rubble while its foundation overlaps the site. The original
map supplies the house colour and local lighting. The debris draws under
live sprites and has no hit target, movement cost or radar contact.

Loading a save reconstructs the same sites from the map and live building
IDs. No destruction log or new save field is needed. The lifetime and
visibility policy are OpenYR choices. The exact timing relative to the
destruction animation still needs observation.

## Team colours

In offline skirmishes on The Alamo, all sixteen indices from 16 to 31
were visible on both the occupied office at (70, 37) and the construction
yard at (65, 20). The installed rules describe constant hue, with deeper
saturation as brightness decreases. The darkest entry on each building
was black, even though index 31 in the unit palette still has some red.

For #534 I aligned body frame 2 of the office and frame 0 of the yard to
private captures. I grouped visible pixels by their source index and took
the most frequent RGB565 value in each group. For each index I fitted a
single pair of value and saturation multipliers to the channel intervals
allowed by the display words and the [two local light levels](map.md#local-building-light).
The same coefficients apply to every team. The observations constrain
the coefficients to ranges and do not uniquely identify the original
arithmetic.

Keep the fractional RGB channels from the rules HSV conversion. For each
channel, interpolate from the peak channel towards that channel by the
saturation multiplier, then multiply by the value factor. Round once to
the nearest byte. Apply the map light to those bytes before reducing to
RGB565. Ordinary PAL entries still use six-bit samples. For example,
Cyan index 19 gives (64, 180, 190) before light. Starting with truncated
RGB would give (63, 179, 190) and make the brighter yard too dark.

| Sample | Comparison against the original |
| --- | --- |
| Office, light level 27 | All 817 team pixels per colour in the upper area matched for Yellow, Blue, Red and Cyan. |
| Yard, level 33 | All 16 most frequent shades matched for each of the four teams. The Blue capture had tooltips over 133 of 1,709 positions. |
| Standing Blue GI, heading 32 | All 29 team pixels and 219 ordinary opaque pixels matched at anchor (345, 470). |

The office area covers x 81 to 181 and y 0 to 82 inclusive on the body
canvas. The GI sample uses a separate class light of 1.192. An initial
fit to Yellow, Blue and Red matched 705 of the 817 Cyan pixels. The final
fit includes Cyan. All four teams are calibration samples on one map.
The other teams have regression tests. They still need separate captures.
See the [vehicle measurements](vxl.md#vehicle-comparison-on-the-alamo)
for the limits of this comparison.
