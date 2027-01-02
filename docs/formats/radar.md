# Allied radar presentation

The sidebar now uses `Radar=yes` from the merged rules to find an owned
radar provider. It requires the player's produced power to cover drained
power. Enemy structures and enemy power do not affect this check. Losing
power or the last provider immediately disables minimap input and begins
the closing animation.

The original [Red Alert 2 manual, radar screen section](https://static.wikia.nocookie.net/cnc_gamepedia_en/images/b/b5/Red_Alert_2_-_English.pdf/revision/latest?format=original)
describes the powered-radar requirement and click behavior. With no units
selected, a left click moves the camera; with selected units, it issues a
move order. The native sidebar follows this behavior and supports camera
dragging while no units are selected. Right click clears selection and
placement. Ctrl+Shift-click or an armed A shortcut requests Attack-move with
the same intent as a click on the field (#506). Either modifier alone uses
ordinary Move. Original YR input details still need a live comparison.

An active keyboard pan owns camera navigation (#520). With no units selected,
a radar press during the pan leaves the camera and current command mode
alone. Opposing arrows with zero net direction and a fresh press after key
release allow radar navigation. With selected units, radar presses can still
submit orders during keyboard pan.

## Retail data

The installed `RULESMD.INI` declares `Radar=yes` on `GAAIRC`, `AMRADR`,
`NARADR`, `NAPSIS`, `GASPYSAT`, `CACHIG05` and `CANEWY05`. The first four
combat radar providers drain 50 power; `GASPYSAT` drains 100. The sidebar
checks the actual owned building kind, including captured foreign or tech
providers, rather than a hardcoded Allied building id. Explicit
`RadarInvisible=yes` excludes a kind from the minimap. Unspecified flags
currently mean false; stealth and detection behavior are not implemented.

`SIDEC01.MIX/RADAR.SHP` has 33 complete 168x110 canvases. Frame 0 contains
the Allied emblem. Subsequent frames flash and dissolve it; frame 32 has
an empty display. The source sheet draws at panel-relative (0,48).
The open display interior is (14,50,140,104), with a one-pixel border,
based on the [original-game screenshot](https://www.mobygames.com/game/5120/command-conquer-yuris-revenge/screenshots/windows/55949/)
used for the sidebar geometry.

All frames are decoded once through `SIDEBAR.PAL`. The presentation clock
advances one frame per two simulation ticks, reverses from its current
frame on availability changes and stops at either end. Repeated drawing
or observing the same tick does not advance it. This cadence is provisional,
not measured original timing. Fresh sessions or restored saves with active
radar start at the open endpoint. Transition phase is not saved.

## Terrain and live objects

The minimap is built from cell metadata, without shrinking the world image
or baking unit/building art into its background. The map's theater tileset
resolves each TMP and subtile. Its two RGB radar fields supply a mean
terrain color. The exact original use of the pair, elevation and lighting
remain unverified; the current mean is a presentation approximation.

Coordinates use the map's isometric cell projection. For map width `W`,
the base radar pixel for cell `(x,y)` is:

```text
rx = x - y + W - 1
ry = floor((x + y - W - 1) / 2)
```

The image crops to `[Map] LocalSize` with horizontal coordinates doubled.
EB1 has Size 60x62 and LocalSize (2,4,56,52), producing a 112x52 terrain
image. Its embedded preview is 118x61, consistent with a two-horizontal,
one-vertical projection scale for the full map. The map fits inside the
140x104 interior while preserving aspect ratio and centering letterboxing.
This establishes an internally consistent projection, not exact original
radar scaling or clipping across all maps.

The painter samples cached terrain colors, then current resource cells,
current building footprint cells and current unit positions. Owner colors
use the same rules color conversion as world sprites. Ore/gem marker colors
are provisional. Resource depletion and unit/building removal do not leave
stale art. Powered radar reads the local player's exploration state (#694).
Visible cells keep their normal terrain colors, explored cells outside
current sight use half brightness when explored-terrain fog is enabled,
and unexplored cells draw black.
With `FogOfWar=no`, radar keeps showing live resources, units and building
cells on explored ground after a scout leaves (#946). With fog enabled they
require current sight. Each building cell is tested separately. Matches
without sight tracking use the full map. Powered radar navigation still
samples the underlying terrain.

The simulation tracks each participant's visible and previously explored
cells independently (#694). New matches measure `Sight=` from each mobile
unit's cell or a building's first foundation cell. The controller of an
occupied civilian building gets the building's sight on arrival. Neutral
bunkers have a separate [discovery rule](#sight-from-occupied-buildings).
Radii are bounded to 0 through 32 cells. A type without a radius
reveals its own occupied cells. Missing map cells never reveal. Current sight
rebuilds after each simulation tick while the explored layer accumulates,
independent of radar power. The authored radar test scouts a hostile unit,
part of a building and an ore cell, then saves while radar is offline. Power
recovery restores the dim terrain and current scout area.

Free-for-all simulation can track a third participant with the same sight
rules (#695). Each configured owner has independent terrain knowledge.
Neutral and unregistered owners have no viewpoint. Save and reload preserve
all three layers. The current radar still renders the human viewpoint.

The battlefield applies the same rule to live contacts, harvest previews,
projectiles, smoke and impacts. Trails require both endpoints to be visible.
A building becomes a contact when a foundation cell is visible. A neutral
[roof at the edge](#neutral-roofs-at-the-shroud-edge) can appear earlier.
Hover and direct orders check the individual cell under the cursor (#948).
Issued orders and simulation targeting continue to run as before. With fog
enabled, the app has no saved image of a building last seen by a scout.

The battlefield background uses the same three knowledge states as radar.
Unexplored terrain is black. Remembered terrain uses half RGB brightness
when explored-terrain fog is enabled and full color when it is disabled.
Currently visible terrain uses its full colour. After drawing world objects
and before drawing the interface, the app blacks out unexplored pixels and
feathers the edges with the installed 60 by 30 shroud and fog masks. This
also clips overhanging structures and explosions. Radar cells stay solid. The background records the
last opaque TMP tile at each sampled pixel, including its extras. This
keeps shading aligned with raised terrain and transparent pixels at every
render scale. Baked overlays and terrain objects record their own cell
(#727). Unexplored ground hides even a known tree's overhang (#1039).
On scouted ground a sprite and its shadow use the object's own cell.
An unexplored object reveals the terrain colour underneath.
Later non-scenery SHP and marker bakes clear the object cell. An opaque
baked voxel sample also clears it. Partially covered voxel samples preserve
the scenery cell and blend the voxel edge over the fallback colour for
unexplored scenery (#729). Original sight geometry,
terrain occlusion, jamming and SpySat remain open.

A camera target now centers its drawn ground point (#129). The app reads
the target cell's terrain height and applies the same `height * 15 / scale`
lift used by live units, buildings, projectiles, effects and box selection.
The old flat centering left a height-4 target 240 framebuffer pixels above
center at 4x zoom. Camera navigation excludes the 168-pixel sidebar from
the viewport, then accounts for zoom. Missing terrain or absent/out-of-grid
cells retain flat centering. The pure flat helper and initial whole-map
centering remain available for their existing callers.

A white rectangle shows the current world viewport. It uses the same
flat world/cell projection for its camera-plane corners and clips to the active
map image. A forced framebuffer no wider than the 168-pixel sidebar still
draws the radar where it fits and omits the world outline (#500). Expanding
the window restores the outline as soon as it has world pixels. Input samples
the same source cell as the painted destination pixel,
so letterboxing, border pixels, empty cells and transitions accept no
orders or navigation. Selected units receive normal `Command::Move` or
`Command::AttackMove` orders; UI input never edits sim positions.

## Explored-terrain fog setting

OpenYR checks `FogOfWar` in the map's `[SpecialFlags]`, then in the merged
`[MultiplayerDialogSettings]`, then in `[General]` (#893, #906). The first
valid Boolean wins. Absent a setting, remembered terrain uses half brightness.
`[General] BlendedFog=no` turns off boundary blending without changing sight.
New and restored sessions read the same settings. Neither flag enters saves.
In the local install, RULESMD.INI disables fog in both sections and enables
blending. EB1, EB2, EB3 and EB5 disable fog explicitly. EB4 inherits the
rules. The precedence is OpenYR policy. [ModEnc](https://modenc.renegadeprojects.com/FogOfWar)
describes the distinction between remembered terrain and unexplored shroud.

### Engineer orders after scouting

In a private offline skirmish on The Alamo, a short-sighted scout revealed
a damaged neutral office at (61, 71) and returned to the starting area.
With `FogOfWar=no`, the building stayed bright and its fires kept moving.
An engineer outside sight range got the green wrench. Clicking the office
sent the engineer over and repaired it (#998). A separate run with a map
override kept the office selected across a save and reload. A distant
engineer could still repair it.

Requesting `FogOfWar=yes` in the map, the loose rules and the skirmish
settings before launch also left the office selectable and repairable.
There was no visible dimming to confirm that fog took effect. This leaves
the fate of an unseen building change under active fog unresolved (#949).

In OpenYR a player must point at an exposed foundation cell. The order
stores the building ID, so each tick checks whether any part of that
foundation is still in sight, or has been explored when fog is off.
The session supplies the same map policy after loading. Computer sight
and automatic targeting keep their own checks.

### Orders into an enclosure

In three private offline skirmishes I put a ring of neutral 2x2 buildings
on flat ground. The test layout used eleven buildings with a gap and twelve
with the ring closed. I selected one tracked unit and pointed at clear
ground inside. Starting positions varied, so the screen coordinates differed.

| Sight | Ring | Cursor | Position after the click |
| --- | --- | --- | --- |
| Short, interior under shroud | Closed | Green move | Outside the ring |
| Short, interior under shroud | Open | Green move | Inside the ring |
| Long, interior visible | Closed | Green move | Outside the ring |

The unit drove up to the closed ring in both trials. The shrouded trials
kept some nearby buildings in sight. The observations cover an enclosure
on continuous ground. They do not establish the stopping cell for every
approach, behaviour across water or what active fog remembers (#949).

OpenYR uses the terrain route for a move to clear ground (#1107, #1108).
The simulation first looks for a complete route around buildings. If that
fails, it follows the terrain route as far as the actual foundations and
diagonal corners allow. This choice of stopping cell is an approximation.
The radar and attack-move use the same rule. Neither was measured separately.

Orders that need to reach a building or vehicle still need an approach.
Their previews use visible contacts, including the whole footprint of a
partly visible building. The simulation rechecks the full map before it
commits a reservation or releases a construction yard.

### Opening sight

Two private offline starts on The Alamo placed a lone Allied vehicle at
(65, 20) with no escorts. Before the first order, two samples 1.28 seconds
apart agreed with the earlier capture. The exact offline tick is unknown.
At native scale the grass at offsets -191 to -123 across and +100 to +138
down had 537 non-black pixels out of 2,691. The old replay had 52 (#1033).

To separate the shape from the fade, repeat the opening with only the
vehicle's sight changed. Compare the ground within two cells of the
nominal radius, excluding scenery and cells with fewer than 280 usable
samples. For each sample divide the brightest captured component by the
brightest unshaded component, skipping denominators below 48. The upper
quartile was zero on covered cells and at least 27% on exposed cells.
A 5% threshold gave the following counts.

| Vehicle sight | Cells sampled | Exposed | Circular rule errors |
| ---: | ---: | ---: | ---: |
| 1 | 28 | 8 | 4 |
| 2 | 48 | 20 | 8 |
| 3 | 76 | 32 | 8 |
| 5 | 120 | 60 | 8 |
| 6 | 148 | 72 | 8 |
| 7 | 166 | 80 | 12 |
| 8 | 183 | 92 | 8 |
| 10 | 187 | 95 | 18 |

For absolute cell offsets `a` and `b`, all 956 observations agreed with
`max(a, b) + floor(min(a, b) / 2) <= Sight`. At six cells this includes
(6, 1) but excludes (6, 2). At ten cells it excludes (8, 6), which the
circle included. OpenYR applies this rule to mobile units in new matches.
The offline measurements cover the starting vehicle on this map.

Deploying the vehicle with sight reduced to two isolated the yard's view
from remembered ground (#1037). Two captures agreed with an unmodified
start. Of 179 cells around the new edge, 90 were exposed. The same rule
with sight eight at (64, 19) matched all 179. Measuring from the nearest
part of the 4 by 4 footprint disagreed on 58. The yard always reveals its
own foundation, even with a smaller range.

The same three yard captures showed black shroud at offsets +120 through
+299 across and -224 through -191 down from (65, 20). At tick 60 the
corrected sight shape alone left 917 non-black pixels there. A known tree
had replaced the ground's unexplored state. Keeping the ground covered
also preserves the mask for any moving object drawn over those pixels.

### Sight from occupied buildings

Private offline matches on The Alamo used the same ground test as the
opening vehicle, with 1,129 eligible cells in each view. The vehicle had
sight six and the yard seven. Map overrides allowed early construction
and varied the sight of each observer independently. Fog was off.
Each comparison keeps ground exposed before the action.

A 3 by 2 barracks at (62, 23) revealed 23, 60 and 88 more sampled cells
at sight five, seven and eight respectively (#1042). Measuring from the
nearest foundation cell with the old circle disagreed on 16, 27 and 35
cells. The opening rule at (62, 23) matched every sample. A separate
2 by 2 power plant at (63, 23) with sight seven added 56 cells, also an
exact fit. OpenYR uses this rule for other owned buildings by extension.

A GI entered a 3 by 3 neutral office at (64, 29) (#1041). The table
compares the view before the order with the view once the exterior
changed. The last row uses the installed ranges for all three types.

| Barracks sight | GI sight | Office sight | New cells | GI circle errors | Office origin errors |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 7 | 2 | 6 | 62 | 39 | 0 |
| 7 | 3 | 8 | 116 | 79 | 0 |
| 5 | 5 | 6 | 64 | 26 | 0 |

The first OpenYR replay spawned a GI by hand outside the barracks.
It missed one cell on departure and exposed an extra one on entry.
[Training through the queue](#infantry-leaving-the-barracks) resolved
both differences.

The office grants sight to the occupants' side once someone enters.
Reserving a place grants none. Property ownership stays with the map.
On evacuation the exterior reverted and scouted ground stayed uncovered.

A neutral 2 by 2 bunker on the same cell behaved differently (#1043).
With the GI stopped at (64, 28) and sight five, 221 cells were exposed
both before and after entry. At sight one the centre (65, 30) was hidden.
Entry raised the count from 187 to 210. The 23 extra cells fit sight
three from the centre, even when the bunker's sight changed from six to
nine. Raising only barracks sight from seven to eight uncovered the
centre in advance. All 215 exposed cells stayed the same on entry.

OpenYR remembers the infantry's last outdoor view before testing the
bunker centre. It records the extra ground only if the centre is still
unexplored. The occupied foundation stays visible for selection and
evacuation. A player's own bunker keeps its normal building sight.
The captures establish changes to explored ground. They leave the
exact timing of the last step, terrain obstruction and live visibility
with active fog unverified.

### Infantry leaving the barracks

Three more fixed-camera trials on The Alamo tracked the first recruit
from the same 3 by 2 barracks (#1046, #1055). With fog off, the base
exposed 150 of 1,129 sampled cells. All three trials reached 160 before
the recruit stepped outside. The ten new cells fit sight five from the
door at (63, 24). The three exterior positions then exposed different
strips. The selected health bars were centred at x 760, 790 and 820,
with top rows at y 319, 334 and 349 respectively.

The test trains a GI and issues Enter through the normal interaction
code. Each number below counts explored cells in a saved layer at the
corresponding stage. A blank means the offline captures missed that
stage. All 1,129 classifications agreed in each of the 11 comparisons.
The middle trial used a slower recruit to separate consecutive steps.
Each comparison pairs equivalent movement stages.

| Outside cell | On exit | First step | Second step | At perimeter | Inside |
| --- | ---: | ---: | ---: | ---: | ---: |
| (62, 25) | 172 | 184 | | 208 | 236 |
| (63, 25) | 170 | 181 | 192 | 206 | |
| (64, 25) | 173 | | 197 | | 237 |

On the first route the door explains (67, 27). The recruit crossed
(63, 26) and (63, 27) before reaching (64, 28). A first step to
(62, 26) would uncover (57, 27), which stayed hidden. The rough strip
on row 26 has [full foot speed](map.md#terrain-classes-for-the-sim).

In new matches a recruit reserves a free front cell and appears at
the door on the production tick. The normal walking clock advances
towards the reserved centre at the outdoor cell's terrain rate.
Sight follows the recruit. A queued move or entry starts from the
landing cell. Stop clears the order and the recruit finishes the step.
A blocked production queue grants no sight. If all three front cells
are unavailable, a recruit can appear directly on another free cell
touching the footprint. When the whole perimeter is blocked, a paid
recruit waits. On a 24 by 24 test map the old search put a recruit from
(10, 8) at (2, 21) beyond a ring of walls. The regression test closes
only the perimeter, reloads the paid order and opens (10, 10). The
recruit reserves that cell without a random draw, then follows the rally
order. Profiles with instant exits keep their earlier search (#1229).

The OpenYR trial starts at the door on tick 154. The three routes
expose 160 sampled cells there, with 159 currently visible. At tick
159 the middle recruit has crossed the cell boundary and the other two
are still in the doorway. Restoring at that tick preserves both the
animation and the walk. A second simulation fixture moves the barracks
from (10, 8) to (3, 4) and repeats all three exit durations.

| OpenYR route | Outdoor centre | Perimeter cell | Inside the office |
| --- | ---: | ---: | ---: |
| Left | 169 | 202 | 209 |
| Middle | 164 | 192 | 199 |
| Right | 169 | 199 | 204 |

The simulation uses the saved random stream to choose a free front
cell. For civilian buildings an open approach favours the middle
of the facing wall or a diagonal final step to a corner. Obstacles,
different ground speeds or extra steps keep the search result.
The walk finishes at the last cell centre before the office grants sight.

The [infantry health strip](shp.md#mobile-health-on-the-field-1127-1128)
locates the sprite independently of the ground cell. Subtract one from
the reported x and add 26 to the first green row to recover the body
anchor. For the left and right recruits that gives (759,345) and
(819,375). This does not establish when each recruit crossed the tile
boundary.

The exit probabilities, precise subcell offsets and time inside the
doorway remain unmeasured (#1057). The right trial cannot distinguish
(64, 28) from (65, 28) by explored ground alone. OpenYR uses (65, 28)
on that route. These trials do not establish a rule for other layouts.

### Neutral roofs at the shroud edge

Three private captures on The Alamo show the top of the oil derrick at
(71, 31) after infantry entered the office at (64, 29). The office had
sight six. Its view stopped short of the derrick's foundation. At native
scale, a 25 by 26 rectangle starting 135 pixels right and 72 down from
the first office cell's centre contained 196 pixels with all three RGB
channels at least 160. The three rectangles were identical. The earlier
renderer showed only ground there (#1045).

Six more offline starts paired the same terrain with and without three
neutral buildings. An unescorted vehicle had sight five, six or nine.
At six, parts of the office at (66, 36), the tower at (72, 37) and the
derrick appeared over explored ground. The tower still projected into
view at five. A check of just the cells beside a foundation misses this
case.

With fog off, OpenYR draws the ordinary map exterior through the same
pixel mask as the ground. This leaves explored terrain, radar contacts
and input unchanged. The exterior uses the map colour and normal idle
layers until the foundation is scouted. That choice keeps live damage,
production and garrison colours private. The captures did not test those
state changes under shroud or establish a rule for active fog (#949).

### Boundary sheets

The installed `RA2.MIX/CONQUER.MIX` contains `SHROUD.SHP` and `FOG.SHP`.
Each has 96 frames on a 60 by 30 canvas. On both sheets, the first four
interior samples occupy row 1 at columns 28 through 31. The widest row
is 15. TMP uses rows 0 and 14 for those spans. Without clamping, reading
the same row missed 60 samples at scale 1 (#903). Moving every sample down
a row covered the diamond but displaced the interior gradient. Keeping the
native row and clamping to the first and last valid rows of each column
covers all 900 terrain pixels at the measured alignment (#1033).

A TMP extra may extend above or below its diamond (#908). On EB2, cell
(116, 154) uses `SLOPE12.TEM` at level 9. Its extra starts 15 rows above
the diamond. Reading those rows directly left bright triangles in the
shroud. For each opaque extra pixel, the installed depth gives the mask
row as `30 - depth`. This equals the nearest row within the same diamond
column. The renderer clamps to that interval after restoring native
coordinates, so no extra depth buffer is needed. A local scan checked
567,640 opaque extra samples in the distinct tile and subtile pairs on
EB1 through EB5, counting each pair once per map. All agreed with the
stored depth. The regression test reads the EB2 slope from the install.

The first 47 frames cover every combination of lighter and darker neighbours.
Edges run clockwise from -Y, then +X, +Y and -X. The corners run clockwise
from screen north. Each dark edge already covers its endpoints. Frames 0-15
encode the four edge bits. Frames 16-31 add independent corners to an edge
pattern, and 32-46 cover corners alone (#904). The installed test samples
four edge midpoints and four corners on each sheet for all 256 neighbour
combinations. It checks the direction of each gradient, not the original
engine's blend arithmetic.

The renderer chooses shroud and fog frames independently. It uses the
darker sample at overlaps, once (#905). Index 127 keeps the colour, 254
is outside the diamond and lower values scale RGB towards black. Missing
or malformed sheets retain hard edges. A missing frame leaves the other
sheet usable. The geometric terrain cell owns the mask, including ground
beneath an undiscovered overhang. Unexplored ground stays black.

### Partial shroud on ground

Two offline starts per sight radius on The Alamo (65, 20) and EB1
(34, 78) held the vehicle still. Sight ten exposed the ground under
the sight-six edge. On each map, all 43,200 samples from 48 flat
diamonds repeated exactly. Of these, 39,467 had partial mask values.
Moving the sampling point by one pixel in any direction increased
mean absolute channel error on both maps (#1038).

Two more pairs on The Alamo used neutral colours with no light posts.
With ambient 1, mask values 49 through 53 shared brightness band 10.
At ambient .75, value 33 gave band 5. Rounding the original 19.5 bands
to 19 first would give 4. These observations support the estimate
`floor(26 * brightness * peak * index / 127)`. Use the
[terrain light](map.md#terrain-light) before clipping, apply the tile
tint to the original palette entry and keep the high 5, 6 and 5 bits
of red, green and blue. Index 127 still preserves the displayed colour.

Cache the result for the viewport. A sprite or shadow drawn over the
ground still needs the fade after compositing. For those pixels, TMP
extras, fog and mixed boundaries, scale the displayed RGB565 components
by `floor(index / 2) / 63` and discard fractions. The fog gradient
has no equivalent capture yet.

The fully revealed samples also exposed a separate difference (#1077).
At sight ten on EB1, 17 cells shared tile 418, subtile zero. Four matched
the base file and 13 matched six lettered alternatives over all 900
samples. See [repeated ground tiles](map.md#repeated-ground-tiles)
for the selection rules and remaining differences.

### Shared rows on flat ground

Each terrain column starts one pixel above the first covered row in
the shroud mask. The two masks above it end on that terrain pixel.
Columns 0 through 29 meet the tile at (x - 1, y), columns 30 through
59 the tile at (x, y - 1). Sample the upper mask at column
`(column + 30) % 60` and row `row + 15`, in full resolution coordinates.
Keep the light and palette of the ground underneath (#1082).

On 64 interior tiles, changing sight from six to ten changed 68 pixels
on EB1 and 62 in the neutral Alamo control. All were the first sample
of their column. The dim control showed no interior changes because
the two mask values can fall in the same [light band](map.md#uniform-neutral-ground).

For another check, include the 48 outer tiles and compare the first
sample of each column with the sight-six captures. Each scene contributes
6,720 samples. These are estimates from applying the two mask positions
to the same selected terrain, including mismatched textures.

| Scene | Ambient | Exact RGB with clamping | Exact RGB with upper mask |
| --- | ---: | ---: | ---: |
| EB1 | 1 | 4,456 | 5,427 |
| The Alamo without posts or tint | 1 | 5,146 | 6,187 |
| The Alamo without posts or tint | .75 | 5,429 | 6,192 |

The adjustment applies only to bare diamonds at equal height. A clear
neighbour leaves the shared sample bright and an unexplored one darkens
it to black. Missing cells, ramps, projecting art and fog retain the
owner's mask. Foreground pixels and hits always use the original mask,
including when a sprite has the same colour as the ground.

## Validation and proof

Synthetic tests check presentation-clock timing, repeated observations,
mid-transition reversals, very large tick jumps, letterboxing and missing
cells. The retail test builds and places a real `AMRADR` through production,
checks all 33 source canvases pixel by pixel, and verifies ownership, enemy
power isolation, player power loss/recovery and provider destruction.
It checks every active minimap click against the actual sampled cell,
viewport clipping, live unit removal and identical active pixels after a
save/load round trip. App tests check elevated centering across map scales
1/2/4, zooms 0.25/1/1.25/4 and three viewport sizes. A height-4 retail EB1
target is selected at the centered point through both click and box paths.
The shared compositor exports flat-control and terrain-aware captures; the
full matrix retains the same sim hash and save bytes. Separate tests check
that radar orders enter the command queue while preserving unit selection.
The cannon proof and CLI headless framing use the same terrain-aware path.
Physical desktop/Retina navigation remains under #97, and original radar
geometry, contour projection and clipping still need #86 calibration.

```sh
OPENYR_RADAR_DUMP=/tmp/openyr-radar-proof cargo test -p yr-app radar -- --nocapture
OPENYR_CAMERA_PROOF=/tmp/openyr-camera-proof cargo test -p yr-app --bin openyr retail_elevated_camera -- --nocapture
cargo run --release -- --load /tmp/openyr-radar-proof/active.oyrsave --frames /tmp/openyr-radar-active 697 730 --passive
```

The retail test exports opening/closing frames and saves for powered,
unpowered, recovered and provider-lost states. These are external proof
artifacts and must never enter git. Source assets remain on the user's
retail install. No original engine source or original binary instructions
were used. Original transition cadence, exact minimap colors/scale,
visibility and input behavior still require oracle observations under #86.


## Attack and news marks (#1922)

An attack on something of the player's leaves a rectangle on the radar that
turns and closes in on the place. Space takes the camera to the latest of
them and, pressed again, to the one before it. `[General]` of the installed
rules sets the pace, and the
[ModEnc pages](https://modenc2.markjfox.net/RadarEventSuppressionDistances)
of the keys describe them. The lists have a number for combat, news, a drop
zone, the base, a miner and a sensed unit, in this order.

| Key | Use |
| --- | --- |
| `RadarEventSuppressionDistances` | cells around a mark in which its kind gets no second one |
| `RadarEventDurations` | ticks for which a mark lasts, for Space and for its neighbors |
| `RadarEventVisibilityDurations` | ticks for which its rectangle shows |
| `RadarEventMinRadius` | the smallest rectangle, in pixels |
| `RadarEventSpeed`, `RadarEventRotationSpeed` | pixels and radians a tick |
| `RadarEventColorSpeed` | change of its brightness a tick |
| `RadarCombatFlashTime`, `FlashFrameTime` | how long an attacked blip flashes, and ticks between changes |

Attacks are red and news is yellow. A
[map tutorial](https://ra2map.com/posts/mission-tips) gives these colors for
the radar events of the map actions. News are a new unit, a captured building
and a repaired vehicle. The marks appear on the ticks on which the announcer
speaks of the same things. A kind without a duration leaves no marks. ModEnc
has further events for a unit that is produced or repaired and for a captured
building, and notes that they "appear not to generate a radar event". OpenYR
shows them as news. Only the player's own losses count, and nothing of
it goes into the match, its hash or its saves.

These are choices, and none has been compared with the original game.

- Space goes through the marks that still last, at most eight, and starts
  again after them. SRN's guide speaks of the last eight events and sets no
  time. It works without a radar as well.
- A rectangle starts at half the longer side of the radar and its brightness
  changes between half and full.
- A blip flashes red, and another hit does not start the flash again while it
  lasts.
- Loading a match clears the marks.

A drop zone and a sensed unit have numbers in the rules, and no mark yet. A
miner that a single hit destroys is marked as combat.

## Native order acknowledgements

Powered radar orders now reuse the world-order feedback text and destination
marker (`docs/order-feedback.md`). The radar queues Move and Attack-move only
for selected owned units with a route under the same movement check used on the
battlefield (#563). The notice reports the accepted count at click time or a
blocked destination if no unit can move there. The command sequence for accepted
units, selection, zoom and camera position are preserved. Camera-only radar
navigation and right-click cancellation clear the notice. The powered radar
uses the same reachable-unit check for hover and clicks (#565). A reachable
selection shows Move or Attack-move, and a fully blocked selection shows the
slashed movement cursor. Empty selections, non-target pixels and conflicting
pointer gestures keep the normal arrow. Destinations
outside the world viewport do not pan the camera. The two-second notice and its
colors/shape are native policies; original radar acknowledgement timing and
appearance have not been measured. Headless input now uses the cached actual
framebuffer size through the same target/navigation helpers as the live window.
