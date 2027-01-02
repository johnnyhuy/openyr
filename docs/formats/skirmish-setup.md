# Skirmish setup controls

The native form now exposes Credits and Unit Count at the original positions.
Both values reach actual match creation, save/load and restart. The player
rows describe the current two-owner Allied sandbox; additional rows are closed.
Country, color, start and team controls remain fixed. Game Speed and the five
game-rule checkboxes remain unavailable until their behavior is implemented.
This is progress toward #96, not complete form or simulation parity.

## Rules and input

The preview loads RULESMD.INI and map overrides together. The form derives
MinMoney, Money, MaxMoney, MoneyIncrement, MinUnitCount, UnitCount and
MaxUnitCount from MultiplayerDialogSettings. This install gives credits
5000 through 10000 in steps of 100, and unit count 0 through 10.
The app bounds malformed limits and values before starting any allocation.
Starting a match captures the displayed values, including clamped defaults.
Switching maps keeps explicit slider choices even when they match the new
map's defaults (#652). Tighter ranges clamp the displayed values and the
values used to start a match. The explicit choices return on a compatible map
(#1370). Sliders without an active override use each map's defaults. An endpoint
key or thumb movement that leaves the displayed value unchanged preserves an
existing choice (#1175). A deliberate value change replaces the override, and
changing a value back to the current map's default clears it.
Starting or restarting a match keeps the form's optional overrides separate
from the session's resolved values (#1183). On return to Skirmish, an
untouched slider still follows the selected map's default.

Tab and Shift+Tab navigate the two sliders and enabled buttons. Arrows adjust
one step. Home and End select the endpoints.
Moving focus stops held Skirmish adjustments (#1191). The next field
requires a fresh adjustment press. Mouse presses select a track value or
begin a thumb drag. Grabbing either thumb retains its value and stops prior
held adjustments (#1275). Enter, keypad Enter and Space leave held thumbs
active on both sliders (#1297). The pointer can still drag, and a fresh arrow
press can adjust the value. While a thumb is held, Control with an arrow,
Home or End leaves the thumb and value intact (#1350). Releasing Control
keeps repeats of the rejected adjustment suppressed. Focus loss, leaving
a menu and mouse release clear drag state. Menu input does not reach the
world.
Full track clicks and thumb drags reach the map's exact credit limits when
the interval has a partial increment (#618). Interior motion retains its
existing increment rounding. Authored rules exercise aligned and unaligned
limits in three native handler layouts.

Original observations use guarded public Win32 controls and renderer PrintScreen
output. No original implementation or process memory was read. The public
[trackbar messages](https://learn.microsoft.com/en-us/windows/win32/controls/trackbar-control-reference)
and [trackbar notifications](https://learn.microsoft.com/en-us/windows/win32/controls/trackbar-controls)
document the observation interface, not the original control's internal code.
The original returned the current scalar values but zero for its standard
range queries. Home left Credits unchanged. Guarded clicks verified the
endpoints and the 7400-credit/5-unit midpoint, then restored 10000 and 10.

## Team selector

I sampled the colour well at (436, 70) on the 800x600 setup page after
selecting each named colour in an offline game. The original order is
Yellow, Red, Blue, Green, Orange, Cyan, Purple, Pink. OpenYR stores Purple
as ID 5 and Cyan as ID 6. The menu translates between rows and IDs when
showing a selection, checking availability or choosing a colour (#970).
Existing matches keep their team colours.

The original well showed (216, 224, 8) for Yellow and (40, 116, 224)
for Blue. These are unexpanded RGB565 channel values. The other six
swatches matched the corresponding rules colours after conversion.
The two observed substitutions apply only to the standard menu colours.
Mods can still supply custom colours. The loading screen, radar and
battlefield continue to read the rules (#971).

## Renderer measurements

| Element | Observed position |
| --- | --- |
| Credits label | x=302, y=314 |
| Unit Count label | x=302, y=341 |
| Credits track | x=404, y=314, 22px high |
| Unit Count track | x=404, y=340, 22px high |
| Thumb travel | 66px |
| Each value-well interior | x=485, 48x22 |

The retail thumb is LOCALMD.MIX PCX entry `5c26a605`, 12x22, using its embedded
palette. Its filename is unresolved. Initial thumbs run from x=404 to 470;
after interaction they run from x=405 to 471. That presentation state is
separate from the selected value. The original midpoint puts the credit thumb
at (436,314) and the unit thumb at (438,340). Values use GAME.FNT at the
observed baseline and center. Bevels and track backing use the measured RGB565
composition already verified for the chooser.

The Credits well expands when a value needs more than the stock 48 pixels
(#1372). The complete number remains readable through the supported
1,000,000,000-credit limit. Tall or exceptionally wide digits use the
fallback font. The track and thumb keep their measured positions and hit area.

The speed selector fits the current value and arrow to separate widths.
The four popup choices use the same measurement within their rows. If an
installed bitmap is too wide, the built-in face keeps the full label
readable. Fitting bitmap text keeps its original glyphs. Authored checks
cover both 800x600 and 640x480 and select a speed using the same popup
coordinates (#1726).

Participant dropdown arrows fit within the interior of their fields
(#1728). The Country and Color arrows use the built-in glyph when the
installed one is too wide, and a fitting glyph keeps its own shape.
Authored frames at 800x600 and 640x480 check the two visible participant
rows, their color swatches, the focus line and the country and color
selections opened at the arrow coordinates.

Skirmish popup choices use the built-in face when the installed glyphs
are too wide and the complete label fits that face (#1756). A fitting
installed bitmap keeps its glyphs. Color labels measure the width left
after the swatch. Authored checks compare Country and Color rows at
800x600 and 640x480, including the unavailable color and row selection.

The closed Country selector uses the same label fitting rule within the space
left of its arrow (#1779). The full name stays readable when it fits the
built-in face and the installed font is too wide. Authored frames check the
two participant rows at both sizes. A fitting bitmap keeps its glyphs.

When the thumb PCX is missing or invalid, the compositor draws a gray beveled
thumb at the same position and size used to start a drag (#653). A valid
thumb uses its own embedded palette even when other widget art is missing.
Authored frames cover both endpoints, the midpoint and the valid PCX path.

Short Game uses a beveled checkbox when its PCX is unavailable (#655).
The checked mark still follows the selected game rule. Compositor checks
cover mouse toggles with missing artwork and with an authored PCX.

Five safe original crops at `(300,310,236,54)` cover both controls. Their UTC
receipts and source PNG hashes are in the proof bundle:

| State | Credits | Units | Receipt finished UTC on 2026-11-02 |
| --- | --- | --- | --- |
| Initial untouched | 10000 | 10 | 05:39:16 |
| Both maximum | 10000 | 10 | 06:18:11 |
| Minimum credits | 5000 | 10 | 06:17:05 |
| Both minimum | 5000 | 0 | 06:17:34 |
| Midpoint | 7400 | 5 | 06:55:07 |

`retail_setup_sliders_match_complete_original_captures` checks all 12744
RGBA pixels per state, including both value wells: 63720 samples with zero
differences. Initial untouched thumbs, interacted endpoints and midpoint all
match. The regression skips when the retail install is absent; no images
are fixtures.

The numeric well uses three classic PCX pieces from LOCAL.MIX, nested in
RA2.MIX as entry `a8548fd9`. The corresponding replacement skin in LOCALMD.MIX
does not match these controls. Each PCX uses its embedded palette:

| Piece | Entry ID | Dimensions | Raw PCX SHA-256 |
| --- | --- | --- | --- |
| Left cap | `4c8719b4` | 8x24 | `73e1505ad0cabef8f61aa1bf50c1383ac46c75ac0c2f7c4d94760397f481d446` |
| Center | `802d192a` | 114x24 | `38736874bee0c1461519d243ae1159ffe8ef4b9c6416a782b2e61319baf4f78c` |
| Right cap | `25b63aad` | 10x24 | `289788a3bafa7b56373875ae52ccc890d5fe84075ef7769cb46e02172fd66f59` |

The measured control is 50x24. Place the caps at x=0 and x=40; center the
114-pixel strip across the full control at x=-32, clipping it between the
caps. This exposes center columns 40 through 71. Do not scale the strip.
Copy only the interior `(1,1,48,22)` so the already verified bevel remains.
Filenames are unresolved; the loader scopes these IDs to LOCAL.MIX and
requires the measured dimensions.

The independent search compared every possible contiguous 32-pixel center
crop and nearest, bilinear, bicubic and Lanczos resizing against the exposed
background pixels in eight original Credits/Unit Count wells. Only source
column 40 matched every sample. The untouched Game Speed well was a separate
holdout: 1030 background pixels matched in each of four captures, with only
the yellow digit excluded from that texture-only check. Game Speed remains
unavailable in the native form. This evidence establishes this 50x24 skin
composition; other control sizes and game-speed behavior remain uncalibrated.
Failed models and the original pre-fix differences remain in the proof bundle.

## Mobile skirmish openings

Offline observations on The Alamo (`XMP29U2.MAP`, start 2, 10,000 credits,
Short Game on) showed one construction vehicle, no buildings, no miner and
an empty production panel before deployment (#935, #1000). The American
start at zero kept playing with only its construction vehicle. These are
escort counts from individual starts, excluding the construction vehicle.

| Country | Unit slider | Vehicles | Infantry |
| --- | ---: | ---: | ---: |
| America | 0 | 0 | 0 |
| America | 6 | 3 | 3 |
| America | 10 | 5 | 5 |
| Russia | 6 | 3 | 2 |
| Russia | 10 | 4 | 12 |
| Yuri | 10 | 5 | 5 |

In the Allied run, moving infantry alongside the vehicle changed the deploy
cursor to a red prohibition sign. D left the vehicle in place. A neighbouring
vehicle blocked the Soviet start the same way (#693). After driving clear,
the Allied second click and Soviet D each produced a primary yard at the
new vehicle location, in the player's colour with a full health bar.
Yuri deployed at the start. Each side gained its first power plant icon.
The Soviet and Yuri defence tabs also became available. These observations
cover undamaged vehicles. They do not measure warning latency, exact cell
boundaries or damaged vehicle health conversion.

A separate offline run varied start positions, sight and vehicle durability
to observe the computer. It fielded a mobile vehicle, then a yard and power
plant. OpenYR reserves each yard's rules footprint before placing escorts
and issues the computer order on the first live tick. It uses the same
placement checks as the player. The refinery supplies its configured miner
or workers. Vehicle centres on clear ground were 120 pixels vertically
or 240 horizontally from the start at the corners of the formation. OpenYR
uses a four-cell ring. Outside the two Soviet samples the native split
gives half the slider value to vehicles, rounded down, and the remainder to
infantry. Computer timing and the general force selection algorithm remain
unverified.

### Infantry groups at the start

I measured the centres of selected infantry health strips in private
offline skirmishes on The Alamo, start 2 (#1002). Each row records the
number of people sharing each occupied tile. I used the same strip row for
every measurement, so the distance from a strip to the ground cancels out.

| Side | Unit count | Clear ground | All eight starting points blocked |
| --- | ---: | --- | --- |
| Russia | 10 | Four trios in both runs | Twelve singles |
| America | 10 | One trio and two singles | Five singles |
| Yuri | 10 | One trio and one pair | Unchecked |
| Russia | 6 | A pair, then two singles | Unchecked |
| America | 6 | A pair and a single | Unchecked |

All ten clear-ground trios had two strips on the same row, 30 pixels
apart. The third was midway between them and seven pixels lower. In the
three pairs, the higher strip was 15 pixels to either side of the lower
one. For the blocked runs I placed one neutral barricade at each of the
eight points on the four-cell ring. All 17 infantry positions fitted the
same three offsets on distinct tiles next to a barricade.

OpenYR uses these offsets from a tile centre. The fixed-point coordinates
fit the relative screen positions. Internal coordinates remain unknown. The three positions together keep the group's centre on the
tile centre.

| Position | Offset in 1/256 of a tile | Rounded pixels at 1x |
| --- | --- | --- |
| Front | (40, 40) | (0, 5) |
| Left | (-84, 44) | (-15, -2) |
| Right | (44, -84) | (15, -2) |

Each side reserves its yard, a tile per vehicle and a tile per infantry
group before anyone uses spare ground. The last group can spread to unused
points on the ring. When all eight points are blocked, displaced groups
try the neighbours of their assigned point. If those are blocked too,
they try the neighbours of their first free tile.

### Which starting points fill first

I compared another nine private starts on The Alamo with the seven
clear starts above (#1070). The construction vehicle was at (65,20).
Clockwise from the top of the screen, the eight points were (61,16),
(65,16), (69,16), (69,20), (69,24), (65,24), (61,24) and (61,20).
The partial obstruction used three neutral barricades at the top, lower
right and left, leaving five points free.

| Ground | Unit count | Starts | Observed positions |
| --- | ---: | ---: | --- |
| Clear | 6 | 5 | The three vehicles always occupied consecutive points. In one run the line crossed the top of the ring. |
| Clear | 10 | 7 | The vehicles could form a single line, split into groups or alternate with infantry. All three Russian starts had four trios. |
| Three blocked | 6 | 2 | Three vehicles and two occupied infantry points filled the five gaps. |
| Three blocked | 10 | 2 | Four Russian vehicles and one trio filled the gaps. Nine infantry stood off the ring. Five American vehicles took all five gaps and the five infantry spread out. |

In a six-unit Russian opening, two strips at (1001,425) and (1031,425)
shared a row. A pair can therefore use the left and right slots together
as well as the two combinations with the front slot.

OpenYR rotates the three vehicles on a clear six-unit start and shuffles
the remaining points. It shuffles the whole ring for denser starts and
partial obstructions. Vehicles take passable points first, then infantry
groups take the remaining ones. These choices reproduce the observed
patterns. The captures do not establish the order of individual vehicles,
the probability of each arrangement or the original random sequence.

The Skirmish menu chooses a seed when it queues a new mobile match
(#1072). Preview and explicit starts keep their existing seeds. A separate
generator uses the match seed to place both sides without advancing the
simulation. Restart reuses the seed and checks the setup fingerprint.
Older saves can still select the fixed ring, earlier group offsets or
separate tiles for each person. For matches with terrain rates, restart
also restores the saved barracks and war factory exit rules independently
(#1073, #1212).

### Infantry around a partly blocked start

In 14 private offline starts with the unit count set to 10, all 90
displaced infantry stood one tile from one of the eight starting points.
Every run had at least one person beside a vehicle. Five runs included
pairs on shared tiles (#1074).

| Map and start | Runs | Beside a vehicle | Beside a barricade | Beside another group | Shared pairs |
| --- | ---: | ---: | ---: | ---: | ---: |
| The Alamo (65,20) | 8 | 28 | 19 | 4 | 5 |
| XEB1.MAP (34,78) | 6 | 21 | 13 | 5 | 2 |

I counted the two ten-unit blocked runs above and twelve more. Both sides
played both maps with two, three and four neutral barricades. Numbering
the points clockwise from zero at the top, the sets were (1,4), (0,3,6)
and (0,2,4,6). The Alamo also had a Russian run with only point 0 blocked.
All three displaced people in that run stood beside the vehicle at point 6.

Each 13 by 13 patch around the start was flat, at level 2 on The Alamo
and level 4 on XEB1.MAP. I used vehicle health strips to locate the ring
in each capture. The three offsets per tile above gave distinct pixel
positions across each patch. Each capture had exactly one alignment
that placed all strips on available ground within one tile of the ring.
Two strips at (61,21) on The Alamo occupied different slots on one tile.

OpenYR samples from the three slots on each passable neighbouring tile
without replacement. This is a native choice. The observations establish
which positions can be occupied, but leave their probabilities unknown.
Vehicles, yard space and other sides' reservations stay fixed. If there
are too few slots, the original fallback tiles remain reserved. Older
saves can still select the previous search beside the obstruction.

### Mobile starts beside deposits

Moving The Alamo's second waypoint to (64, 29) put ore under the last
row of a prospective Allied yard at y=31. In private offline starts with
zero escorts and sight five, six and nine, the exposed cells matched
(64, 29) in all 1,129 samples per run. OpenYR had centred the vehicle
on the nearest clear yard at (63, 28), shifting the sight boundary 30
pixels up. In a separate offline run, pressing D at the waypoint left
the vehicle mobile. After a move to clear ground, D opened a yard.

OpenYR keeps the player's vehicle on the waypoint if the reserved yard
contains that cell and deposits or blocked dry ground obstruct the
proposed footprint. The reserved site stays clear of escorts. Computers
still need immediate deployment. On load the old starting position is retried only against the
saved setup fingerprint (#1051). The same rule covers gems by inference.
The measurements cover ore with fog off.

On the [flat course](map.md#land-movement-on-a-flat-course), blocking
rough ground from (62,62) to (64,64) left the player at (60,60).
The cursor rejected deployment there. Moving to (60,59) allowed the
yard to open. The same OpenYR trial reached the free site at tick 18
and deployed on tick 44 (#1060).

### Turning before deployment (#1006)

Private offline captures on The Alamo at game speed 1 show all three
construction vehicles turning before the first yard platform. The installed
rules give `AMCV`, `SMCV` and `PCV` a turn rate of 5. Separate Allied
runs with no escorts established the endpoint. Moving north-east first
left the same orientation as at spawn. The vehicle then rotated clockwise
through screen right and down before facing south-west. Moving south-east
first left a quarter turn. Moving south-west first gave a yard on the first
post-order sample with no visible turn.

Two stationary Allied openings used the rising credits display as a step
counter. In one, the last sample before the order showed 5577, the vehicle
was still present at 9417 and the first yard sample showed 9552. In the
other those values were 3289, 6864 and 7436. The Structures tab became
available with the yard in both runs. The input falls between captures.
These samples support about 26 steps for a half turn, without resolving
the exact order acceptance step or the last fraction of a turn.

OpenYR starts mobile construction vehicles at heading 0 and turns towards
128 (cell +y). Deployment uses `ROT` in 256ths of a turn per simulation
step. At 5 this takes 26 steps from 0, 13 from 64 and no extra step from
128. The shorter arc wins, with an exact tie going clockwise. Zero or
missing rates keep immediate placement. The vehicle keeps its location
and sight until placement. The final check uses its current health and
the current footprint. A failed check leaves the vehicle in place. The
interruption and late obstruction rules are native policies tested with
authored fixtures. This measurement does not cover the mobile refinery.

### Yard placement (#1026)

On The Alamo the terrain around the second start put the centre of map
cell (65,20) at screen pixel (1014,315) before and after deployment.
The completed Allied, Soviet and Yuri yard canvases centred 45 pixels
above the start. The [building measurements](shp.md#building-canvas-position-1021)
put the first tile of each 4x4 yard at (64,19). The site extends through
(67,22), inclusive.

OpenYR reserves that site for the opening and checks it at the start
and end of the turn. For each axis, subtract `(size - 1) / 2` rounded
down from the vehicle cell. Packing adds that same offset back.
This inverse is a native rule. The offline samples cover deployment.
Mobile refineries keep their existing offsets. A save made during the turn
uses the new clearance check when it resumes. Placed buildings retain
their saved cells.

### Primary production buildings (#1004)

In an offline Allied opening on The Alamo at speed 3, the selected
construction vehicle deployed after the pointer moved away. The first
visible yard frame showed selection corners, a health bar and Primary.
The label stayed through construction. Right-clicking cleared selection.
Hover alone showed health and the building name. Selecting the yard
brought the label back. The selected barracks and war factory each had
their own label.

A private test map provided a second construction vehicle. The first
yard kept its label. Selecting the second yard showed the bar alone.
Clicking the selected yard moved the label to it. Clicking it again
kept the label. After selling it, selecting the surviving yard showed
only the bar until another click made it primary.

The English installation resolves `TXT_PRIMARY` in `RA2MD.CSF`. The
seven glyphs in `GAME.FNT` span 40 pixels including the six gaps.
Both yard samples had a 49 by 21 black label with a one-pixel yellow
border (RGB 240, 248, 64). Its centre was 66 pixels below the top of the
bar at 1x on the Allied yard. The barracks sample gave the same distance.
Across all three yards the label centre stayed eight pixels below the
first tile's top vertex. Measuring the [strip itself](shp.md#building-health-strips-1028)
put the white top corner 60 pixels above that vertex for Allied and Yuri
yards and 90 pixels above it for the taller Soviet yard.

OpenYR scales the anchor and keeps the text at native size. If the anchor is
visible near a viewport edge, the entire badge stays inside the world area
(#1368). The authored yard checks both vertical edges at 1x and 2x and a
viewport shorter than the badge.
OpenYR applies the sale rule to packing, destruction and capture. It lets the first
surviving building host production while the label is vacant. These
choices and the transfer of paid work to a different exit have coverage
in the native tests. The offline comparison covered the label changes.
Queue behaviour still needs an independent comparison.

### Moving a yard (#1020)

In the offline skirmish recorded in [#1020](https://github.com/johnnyhuy/openyr/issues/1020),
a click on grass at screen pixel (776,292) with MCV Repacks on sent
the selected yard to that spot as a vehicle. The sidebar cleared and
the vehicle stayed selected.

OpenYR enables the setting by default to retain the Deploy key in old
matches. Turning it off prevents both the ground order and packing a
yard with D. It does not affect the mobile refinery. With it on, another
ground order before the next tick replaces the destination. Stop cancels
the pending order, or stops the vehicle after packing. The simulation
checks the exact destination and route before releasing the foundation.
Shroud conceals occupancy from the cursor.

The last yard's paid work waits until another yard is available. A
surviving yard can continue it immediately. These are OpenYR queue rules.
The offline observation did not establish how paid work transfers or
how long packing takes.

### Packing before driving (#1265)

The [reduced turn rate trial](audio.md#mcv-deployment-707-1262) separated
the spoken reply from the engine start. The yard remained visible between
the events. Normal turn rates, the Deploy key and the exact time the
foundation becomes passable still need independent measurements.

OpenYR plays the [construction frames](shp.md#construction-after-placement-1003)
in reverse for a ground order or D. The estimate uses each clip's own
frame count and delay. An unfinished yard reverses only the ticks it has
already shown. Without a usable clip or with the older instant deployment
rules, conversion stays immediate. Mobile refineries keep their own rules.

The yard keeps its footprint, health, selection and clickable pixels.
It stops hosting production on the order tick. A second yard can take
over the paid queue. Otherwise the queue waits. Stop returns the yard
to service. A replacement destination keeps the original deadline.

On the tick after the last frame, the simulation checks the vehicle cell
and the entire route again. If either is blocked the yard stays in place.
Otherwise the vehicle takes over with the yard's current health fraction.
Selection follows only if the player still has that yard selected.
D alone leaves the vehicle stationary.

## The vehicle list (#1814)

Each side starts with four vehicles in fixed slots. A new match adds these
after every other slot, so the earlier ones keep their numbers.

| Vehicle | Countries | Needs | TechLevel | Cost |
| --- | --- | --- | --- | --- |
| Gattling Tank `YTNK` | Yuri | `YAWEAP` | 4 | 600 |
| Tank Destroyer `TNKD` | Germany | `GAWEAP`, `RADAR` | 2 | 900 |
| Tesla Tank `TTNK` | Russia | `NAWEAP`, `NARADR` | 10 | 1200 |
| Mirage Tank `MGTK` | the five Allied countries | `GAWEAP`, `GATECH` | 9 | 1000 |
| Construction vehicle `AMCV` | the five Allied countries | `GAWEAP`, `GADEPT` | 10 | 3000 |
| Construction vehicle `SMCV` | the four Soviet countries | `NAWEAP`, `NADEPT` | 10 | 3000 |
| Construction vehicle `PCV` | Yuri | `YAWEAP`, `YAGRND` | 10 | 3000 |

The values come from the installed `rulesmd.ini`, read on 31 December 2026.
OpenYR names the seven types and reads the rest from the rules in use:
`Owner`, `RequiredHouses`, `ForbiddenHouses`, `TechLevel`, `Prerequisite` and
`Cost`. A map or an add-on can withdraw one or change what it needs. If an
add-on also lists one of them in its `[VehicleTypes]`, it keeps the slot that
the add-on gives it and appears once.

A match keeps its list. The save records it as [`roster`](save.md#envelope),
and a restart uses the list of the match it restarts. Starting a match from
the Skirmish page always uses the current list, even when the page still
holds the settings of an older match that was loaded before.

A construction vehicle leaves the war factory like any other vehicle and
deploys into a second yard. The yards share one structure queue and one
defence queue. The first yard stays the primary one. Buildings can then go
beside the second yard, since placement measures from any building of the
player's base. Either yard can be packed while the other keeps working. In a
short game an undeployed construction vehicle keeps the player in the match,
as the starting one does.

The computer does not build any of these. Its generic queue holds one
vehicle, one infantry type and four structures of its side, chosen by name,
and an attack team adds its own members. None of that depends on slot
numbers, so its choices and the random draws are the same with either list.

None of this has been compared with a running copy of the original game. The
order of the slots is known to differ. The
[ModEnc page on cameo sorting](https://modenc.renegadeprojects.com/Cameo_Sorting)
puts the player's own side first, then the lower `TechLevel`, the lower cost
and the name. OpenYR shows slots in list order.

The Mirage Tank [holds position on guard](rules.md#guard-pursuit) in a new
match and approaches on a direct attack. The tree disguise is still missing.
It is drawn with its turret model although the rules set `Turret=no`.
The elite `EliteSecondary` it names has no ordinary secondary, so an elite
one fires its usual gun.

## The infantry list (#1814)

Each side starts with three infantry types in fixed slots, followed by its
engineer when field rules are on. Roster 2 adds four more infantry types
after the roster-1 vehicles, so every slot of rosters 0 and 1 keeps its
number.

| Infantry | Countries | Needs | TechLevel | Cost | Limit |
| --- | --- | --- | ---: | ---: | ---: |
| Tanya `TANY` | the five Allied countries | `GAPILE`, `GATECH` | 9 | 1500 | 1 |
| SEAL `GHOST`, image `SEAL` | the five Allied countries | `GAPILE`, `RADAR` | 9 | 1000 | none |
| Boris `BORIS` | the four Soviet countries | `NAHAND`, `NATECH` | 9 | 1500 | 1 |
| Virus `VIRUS` | Yuri | `YABRCK`, `RADAR` | 1 | 700 | none |

The values come from the installed `rulesmd.ini`, read on 1 January 2027.
OpenYR names the four types and reads `Owner`, `RequiredHouses`,
`ForbiddenHouses`, `TechLevel`, `Prerequisite`, `PrerequisiteOverride`,
`Cost` and `BuildLimit` from the rules in use. A map or an add-on can change
or withdraw any of them. If an earlier slot (such as an add-on specialist
slot) already lists one of them, it keeps that slot and appears once.

`GHOST` sets `PrerequisiteOverride=CAWA2A,CAWA2B,CAWA2C,CAWA2D`. Public
modding descriptions (and the comment in `rulesmd.ini`) state that owning
any one building listed in `PrerequisiteOverride` satisfies the unit's
prerequisites in place of `Prerequisite`. OpenYR honours this when checking
prerequisites while still requiring a live barracks to train infantry.
Without a barracks the order is refused, with either kind of start.
Matches with roster 0 or 1 go on ignoring the setting.

Tanya and Boris carry `BuildLimit=1`, so a second one cannot be queued while
one is queued or alive, and opens again once she or he dies. Both set
`Crushable=no`, so enemy crusher vehicles cannot run them over, whereas the
SEAL sets `Crushable=yes` and Virus uses the default crushable behaviour.
All four gain veteran and elite ranks and switch to their elite primary
weapons (`DoublePistolsE`, `MP5E`, `AKME`, `VirusgunE`).

OpenYR plays `Ready`, `Walk`, `Idle1`, `Idle2`, `FireUp`, `Die1` and `Die2`
from each type's `Sequence=` in `artmd.ini`, including Boris's shifted layout
(`Idle2` of 20 frames, `Die1` at 139, `Die2` at 154, `FireUp` at 169) and
Virus's `GenericMDSequence` (`FireUp` at 204). Firing points read
`PrimaryFireFLH` (`100,0,100` for Tanya, SEAL and Boris; `80,0,85` for
Virus). `FireUp=3` and `FireUp=5` in `artmd.ini` are not used as pre-fire
delays. Prone and crawling sequences (`Crawl`, `Prone`, `FireProne`, `Down`,
`Up`) are not wired to simulation state yet, so no infantry crawls and
Boris's `Crawls=no` is naturally respected.

All four can board ordinary infantry transports (`HTK`) and the Allied IFV
(`FV`). Tanya, the SEAL and Boris set `IFVMode=4`, which selects `FV`
`Weapon5=CRMP5` (125 damage, ROF 10, range 7, `HollowPoint3`, `SealAttack`)
and turret index 1 (`FVTUR1`). Virus sets `IFVMode=14`, which selects
`Weapon15=CRVirusGun` (125 damage, ROF 80, range 12, `Virus`, `VirusAttack`)
and turret index 3 (`FVTUR3`). Both match the installed `FV` rules today.

The computer does not build these four types. Its offered builds, produced
units and random draws remain unchanged across rosters 0, 1 and 2.

Several rules features on these four units remain unimplemented and harmless
today. None of this has been compared with a running copy of the original
game.

- Placing charges (`C4=yes`, `Secondary=Sapper`) on Tanya and the SEAL is
  missing. Neither fires `Sapper` as a gun, even next to its target. Ordered to attack a tank
  or building, they fire their primary gun (`DoublePistols` deals 0 damage
  to heavy armour and 1 to steel; `MP5` deals 1 damage to both).
- Swimming (`SpeedType=Amphibious`) on Tanya and the SEAL is missing. They
  walk on land and stop at the edge of water without entering water cells.
- Boris's airstrike (`Secondary=Flare`, `AirstrikeTeam=2`, `BPLN`) is
  missing. He never fires `Flare` as a gun and never plays
  `BorisAirstrikeVoice`. Ordered to attack a building, he fires `AKM` for 0
  damage against steel and concrete.
- The poison gas cloud spawned by Virus victims (`VIRUSD`
  `SpawnsParticle=VirusCloud1`, `NumParticles=3`) is missing. Lethal shots
  play the `VIRUSD` death clip (`InfDeath=8`), without spawning clouds.
- Unconditional `SelfHealing=yes` (#1799) on Tanya, Boris and other field
  units is active in new matches (roster 10 / `SetupMode::radiation`),
  healing 1 HP every 15 ticks on the field without double-healing elites.
  Older saves keep rank-only `SELF_HEAL`.

Tanya and Boris set `ImmuneToPsionics=yes`, so nobody can take their minds.
Boris also sets `ImmuneToPsionicWeapons=no`, so a psychic wave hurts him.

```sh
cargo test -p yr-app --lib roster -- --nocapture
cargo test -p yr-app --bin openyr ownership::roster -- --nocapture
```

## The rockets and bombers (#1814)

Roster 3 adds the V3 Launcher, the Terrorist and the Demolition Truck after
the roster-2 infantry, so every slot of rosters 0, 1 and 2 keeps its number.

| Unit | Countries | Needs | TechLevel | Cost |
| --- | --- | --- | ---: | ---: |
| V3 Launcher `V3` | the four Soviet countries | `NAWEAP`, `NARADR` | 3 | 800 |
| Terrorist `TERROR`, image `TRST` | Cuba | `NAHAND`, `RADAR` | 5 | 200 |
| Demolition Truck `DTRUCK`, image `TRUCKA` | Libya | `NAWEAP`, `RADAR` | 10 | 1500 |

The values come from the installed `rulesmd.ini` and `artmd.ini`, read on
2 January 2027. OpenYR names the three types and reads `Owner`,
`RequiredHouses`, `ForbiddenHouses`, `TechLevel`, `Prerequisite` and `Cost`
from the rules in use. A map or an add-on can change or withdraw any of them.
An earlier add-on vehicle slot for `V3` or `DTRUCK` or specialist slot for
`TERROR` keeps its place and appears once.

The V3 Launcher uses `crates/yr-sim/src/launcher.rs` for its `V3ROCKET`
payload. On the rack it renders `V3.VXL`. Ordering an attack within its
5-to-18 cell band (`MinimumRange=5`, `Range=18`) launches `V3ROCKET`, plays
`V3Attack` (`AuxSound1`), switches the hull to `V3WO.VXL` (`NoSpawnAlt=yes`)
and holds the rocket on the launch point for `V3RocketTiltFrames=60` ticks
(`V3RocketPauseFrames=0`) while tilting from pitch `0.21` to `0.5`. The
rocket then accelerates at `0.4` up to `Speed=15` (60 leptons per tick) and
hits with `V3RocketDamage=200` and `V3WH` (`CellSpread=1`, `PercentAtMax=.25`,
`TWLT070`, `Explosion09`), or `V3RocketEliteDamage=400` (440 with `FIREPOWER`)
and `V3EWH` (`CellSpread=2`, `PercentAtMax=.5`, `MININUKE`, `ExplosionBarrel`)
when elite. The rack stays empty for `SpawnRegenRate=400` ticks before
returning to `V3.VXL`. Once launched, the rocket is an independent projectile
and finishes tilting, flying and hitting even if the launcher is destroyed
while the rocket is up. Targets closer than five cells are refused.

The Terrorist and Demolition Truck share `Suicide=yes` on their primary
weapons (`TerrorBomb` and `Demobomb`) and `Explodes=yes` with matching
`DeathWeapon` entries. Firing a `Suicide=yes` weapon applies its direct hit
and `CellSpread` splash once, kills the firing unit on the same tick and
suppresses its `DeathWeapon` so it never detonates twice. Both can be ordered
on a unit, a multi-cell building (range is measured to the building edge so
1-cell and 1.5-cell bombers detonate beside any foundation) or the ground next
to them with `Ctrl` plus left-click (`Command::AttackGround`). Splash hits
friendly units and buildings unless a warhead sets `AffectsAllies=no`, which
neither `TerrorBombWH` nor `DemobombWH` does. Kills from a suicide attack
carry the bomber's `ShotOrigin`, while no enemy unit earns kill credit for the
bomber's self-destruction. When shot down before firing, the enemy shooter
earns the bomber's cost in experience and the `DeathWeapon` explodes once via
`crates/yr-sim/src/explode.rs`, playing `MININUKE` (`ExplosionBarrel`) for
`TERROR` and `DEMTEXP` for `DTRUCK`.

`CanPassiveAquire=no` on `V3`, `TERROR` and `DTRUCK` keeps all three from
acquiring targets while idle or on attack-move. `CanRetaliate=no` on `TERROR`
and `DTRUCK` has nothing to switch off, because no unit retaliates when hit
yet. `Trainable=no` on `TERROR` and `DTRUCK` prevents
ranks, while `V3` promotes normally.

`TERROR` omits `Size=` in `rulesmd.ini` while setting `IFVMode=11`. OpenYR
defaults passenger size to 1 for infantry that declare `IFVMode=` without an
explicit `Size=`, allowing `TERROR` to board `HTK` and the Allied IFV (`FV`).
Inside `FV`, `IFVMode=11` selects `Weapon12=CRTerrorBomb` (250 damage, ROF 10,
range 1.5, `TerrorBombWH`, `Anim=RING1`, `Suicide=yes`) and turret index 3
(`FVTUR3`). Boarding clears any prior auto-acquired target and keeps the
loaded IFV from passively detonating; on an explicit attack or ground-attack
order, firing `CRTerrorBomb` destroys both the IFV and the Terrorist inside
instead of releasing the passenger. `FireInTransport=no` on `TerrorBomb` is enforced for open-topped transports
(such as the Battle Fortress, #1856); closed transports (`HTK`) never fire
passenger weapons.

The computer does not build `V3`, `TERROR` or `DTRUCK`. Its offered builds,
produced units and random draws stay identical across rosters 0, 1, 2, 3 and 4.

Several behaviours remain unimplemented and none of this has been compared
with a running copy of the original game.

- Shooting down an in-flight `V3ROCKET` (`Strength=50`, `Armor=special_2`,
  `Category=AirPower`) is missing. OpenYR represents the launched rocket as a
  `Projectile` rather than a targetable aircraft unit, so anti-air weapons
  cannot target or destroy it in flight.
- Radiation from `Demobomb` `RadLevel=100` is active in new matches
  (#1853); older saves before this change omit the `radiation` table and keep
  Demolition Trucks without radiation.
- Retaliation when hit (`CanRetaliate` default yes on `V3`) is missing; idle
  units with `CanPassiveAquire=no` never fire back without an explicit order.
- Open-topped transports are missing, so `FireInTransport=no` has no open-top
  carrier to gate yet.

```sh
cargo test -p yr-app --lib roster -- --nocapture
cargo test -p yr-app --bin openyr ownership::roster::bombers -- --nocapture
```

## The two mind controllers (#964)

Roster 4 adds one soldier and one vehicle after the rockets and bombers of
roster 3, so each earlier slot keeps its number.

| Type | Countries | Needs | TechLevel | Cost |
| --- | --- | --- | ---: | ---: |
| Yuri Clone `YURI` | all ten | `YABRCK`, `NAPSIS`, or `CARUS03` alone | 10 | 800 |
| Master Mind `MIND` | Yuri | `YAWEAP`, `YATECH` | 2 | 1750 |

The values come from the installed `rulesmd.ini`, read on 2 January 2027. The
other nine countries cannot build either building the Yuri Clone needs. They
have to capture them, or hold the Kremlin that `CARUS03` stands for. What the
two can do is described in [mind control](rules.md#mind-control-964).

```sh
cargo test -p yr-app --lib installed_rules_offer_the_two_mind_controllers_last
```

## The Crazy Ivan (#1849)

Roster 6 adds one soldier after the shipyards and first ships of roster 5, so
each earlier slot keeps its number.

| Type | Countries | Needs | TechLevel | Cost |
| --- | --- | --- | ---: | ---: |
| Crazy Ivan `IVAN` | the four Soviet countries | `NAHAND`, `NARADR` | 5 | 600 |

The values come from the installed `rulesmd.ini`, read on 2 January 2027. The
computer does not train him. What he does is described in
[C4 and Crazy Ivan](rules.md#c4-and-crazy-ivan-1849).

```sh
cargo test -p yr-app --lib roster
```

## The dogs and the Terror Drone (#1852)

Roster 7 adds four dogs and the drone after the Crazy Ivan of roster 6, so
each earlier slot keeps its number.

| Type | Countries | Needs | TechLevel | Cost |
| --- | --- | --- | ---: | ---: |
| `ADOG` | the five Allied countries | a barracks | 2 | 200 |
| `DOG` | the four Soviet countries | a barracks | 2 | 200 |
| `YADOG` | Yuri | `GAPILE` | 2 | 200 |
| `YDOG` | Yuri | `NAHAND` | 2 | 200 |
| Terror Drone `DRON` | the four Soviet countries | `NAWEAP` | 4 | 500 |

The values come from the installed `rulesmd.ini`, read on 2 January 2027.
Yuri's two need a barracks captured from another side. What they do is
described in
[attack dogs and Terror Drones](rules.md#attack-dogs-and-terror-drones-1852).

```sh
cargo test -p yr-app --bin openyr ownership::roster::parasites
```

## Harriers and Black Eagles (#1851)

Roster 8 appends the two fixed-wing pad aircraft after the dogs and
the Terror Drone of roster 7, so every earlier slot keeps its number.

| Type | Countries | Needs | TechLevel | Cost |
| --- | --- | --- | ---: | ---: |
| Harrier / Intruder `ORCA` | Allied except Korea | `RADAR` (`GAAIRC` or `AMRADR`) | 3 | 1200 |
| Black Eagle `BEAG` | Korea | `RADAR` (`GAAIRC`) | 3 | 1200 |

The values come from the installed `rulesmd.ini`, read on 2 January 2027.
`GAAIRC` (`ForbiddenHouses=Americans`) and `AMRADR`
(`RequiredHouses=Americans`) become `Role::Airfield` in roster 8 and host the
four-slot aircraft queue. Older rosters keep them as `Role::Combat`. Airfield
docking, flight, reload, crash and visual lifting rules are in
[airfields and aircraft](rules.md#airfields-harriers-and-black-eagles-1851).

```sh
cargo test -p yr-app --lib roster -- --nocapture
cargo test -p yr-app --bin openyr ownership::roster::air -- --nocapture
```

## The Aegis, Sea Scorpion and Dreadnought (#1850)

Roster 9 appends three more ships after the planes of roster 8, so every
earlier slot keeps its number.

| Type | Countries | Needs | TechLevel | Cost |
| --- | --- | --- | ---: | ---: |
| Aegis Cruiser `AEGIS` | the five Allied countries | `GAYARD`, `RADAR` | 7 | 1200 |
| Sea Scorpion `HYD` | the four Soviet countries | `NAYARD`, `NARADR` | 6 | 600 |
| Dreadnought `DRED` | the four Soviet countries | `NAYARD`, `NATECH` | 6 | 2000 |

The values come from the installed `rulesmd.ini`, read on 2 January 2027. What
they do is described in
[the three ships](rules.md#aegis-cruiser-sea-scorpion-and-dreadnought-1850).

A save made before an add-on vehicle was installed lists no slot for it. The
load tries every starting layout again without add-on vehicles, so such a save
keeps its list after the add-on arrives.

```sh
cargo test -p yr-app --lib roster
cargo test -p yr-app --bin openyr ownership::roster::fleet
```

## The Desolator and radiation (#1853)

Roster 10 appends Iraq's Desolator after the ships of roster 9, so every
earlier slot keeps its number.

| Type | Countries | Needs | TechLevel | Cost |
| --- | --- | --- | ---: | ---: |
| Desolator `DESO` | Iraq (`RequiredHouses=Arabs`) | `NAHAND`, `RADAR` | 8 | 600 |

The values come from the installed `rulesmd.ini` and `artmd.ini`, read on
2 January 2027. The computer does not train or deploy the Desolator, so its
offered builds, produced units and random draws stay identical across rosters
0 through 10. Radiation fields, repeating deployment, `SelfHealing=yes`
(#1799), `IFVMode=9` (`CRRadBeamWeapon`, `FVTUR3`) and Demolition Truck
radiation in new matches are described in
[radiation and the Desolator](rules.md#radiation-and-the-desolator-1853).

```sh
cargo test -p yr-app --lib radiation
cargo test -p yr-app --lib roster
cargo test -p yr-app --bin openyr ownership::roster::radiation
```

## The Battle Fortress (#1856)

Roster 11 appends the Battle Fortress after the Desolator of roster 10, so
every earlier slot keeps its number.

| Type | Countries | Needs | TechLevel | Cost |
| --- | --- | --- | ---: | ---: |
| Battle Fortress `BFRT` | the five Allied countries | `GAWEAP`, `GATECH` | 10 | 2000 |

The values come from the installed `rulesmd.ini`, read on 2 January 2027.
`NATBNK` (Yuri's Tank Bunker) was already in the structures catalog; in new
matches `SetupMode::tank_bunkers` enables driving eligible vehicles inside
while older saves and restarts keep it inert. What both do is described in
[open-topped transports](rules.md#open-topped-transports-and-the-battle-fortress-1856)
and [Tank Bunkers](rules.md#tank-bunkers-1859).

```sh
cargo test -p yr-app --lib roster
cargo test -p yr-app --bin openyr ownership::roster::inside
```

## The Dolphin (#1850)

Roster 12 appends the Dolphin after the Battle Fortress of roster 11, so
every earlier slot keeps its number.

| Type | Countries | Needs | TechLevel | Cost |
| --- | --- | --- | ---: | ---: |
| Dolphin `DLPH` | the five Allied countries | `GAYARD`, `GATECH` | 5 | 500 |

The values come from the installed `rulesmd.ini`, read on 2 January 2027. What
it does is described in
[diving submarines and the Dolphin](rules.md#diving-submarines-and-the-dolphin-1850).

```sh
cargo test -p yr-app --lib roster
cargo test -p yr-app --bin openyr ownership::roster::divers
```

## The Robot Tank (#1857)

Roster 13 appends the Robot Tank after the Dolphin of roster 12, so every
earlier slot keeps its number.

| Type | Countries | Needs | TechLevel | Cost |
| --- | --- | --- | ---: | ---: |
| Robot Tank `ROBO` | the five Allied countries | `GAWEAP`, `GAROBO` | 2 | 600 |

The values come from the installed `rulesmd.ini`. The Robot Control Centre
`GAROBO` was already in the Allied building catalog. What hovering and the
Robot Tank do is described in
[hover movement and the Robot Tank](rules.md#hover-movement-and-the-robot-tank-1857).

```sh
cargo test -p yr-app --lib roster
cargo test -p yr-app --bin openyr ownership::roster::robot
```

## Amphibious hover transports (#1850)

Roster 14 appends the three amphibious hover transports after the Robot Tank
of roster 13, so every earlier slot keeps its number.

| Type | Countries | Needs | TechLevel | Cost |
| --- | --- | --- | ---: | ---: |
| Amphibious Transport `LCRF` | the five Allied countries | `GAYARD` | 4 | 900 |
| Armored Transport `SAPC` | the four Soviet countries | `NAYARD` | 2 | 900 |
| Amphibious Transport `YHVR` | Yuri | `YAYARD` | 2 | 900 |

The values come from the installed `rulesmd.ini` and `artmd.ini`. A map that
withdraws a shipyard withdraws its hover transport as well. Earlier rosters
keep their slot indices, setup fingerprints, save bytes and behaviour. What
vehicle boarding, unloading and stateful passengers do is described in
[amphibious hover transports](rules.md#amphibious-hover-transports-1850).

```sh
cargo test -p yr-app --lib roster
cargo test -p yr-app --bin openyr ownership::roster::transports
```

## Demonstration sessions

On EB1.MMX with seed 7 and Yuri at start 1, the buildings around the
worker refinery at (34,76) leave three walkable cells along the north
edge. Previously the starting force occupied all three. New setups reserve
one open cell on the perimeter before placing starting units (#890).
Earlier layouts still load by their setup fingerprint. Returning workers
search for an open cell beside their own refinery (#889). If the whole
perimeter is blocked they retry after ten ticks. The participant test
resumes at tick 128 and delivers 100 credits on tick 749 in both runs.

In the prebuilt demonstration setup the starting count applies to both
generated owners (#166). Zero gives neither owner any generated units and
six gives each six. Both economies receive the selected credits.

A live computer harvester now supplies real resource income instead of also
receiving economy-lite refinery income (#167). Without a live owned harvester,
the existing fallback remains. A controlled tick-150 test first reproduced an
extra 150 credits, then verifies suppression, ownership, save/reload and fallback.
No simulation field or schema was added for this condition.

The simulation accepts a local free-for-all with the human and two computer
controllers (#695). The controllers run in owner order, pay from their own
accounts, and select the nearest entity owned by either rival. Neutral
objects are ignored. Defeating either rival leaves the other eligible for
attack orders. The controller pair and both economies survive a sim
snapshot. Exploration tracks both computer owners and the human when
seeded from this configuration.

`openyr <gamedir> <map> --free-for-all` starts this match directly (#695).
Setup reserves selected waypoint cells before assigning automatic starts in
waypoint order. Three distinct passable cells and space for three construction
yards are required. The computers have separate starting forces, colours
and credits. Both must be eliminated to win, including when Short Game is
enabled. The version-5 match envelope retains the second computer for
reload and restart.

In Skirmish, choose a map with three distinct authored waypoint cells
passable to tracked units. The Free For All checkbox opens the third
participant row (#695, #752).
The caption under the map preview follows the selected mode (#760).
It uses the Free For All menu label while the third slot is active and
returns to Battle when the mode is off. The selected map title stays in
its own row.
Name, country, color and start are editable by mouse and keyboard. Colors
and explicit starting cells are reserved across all three slots. Enabling
the mode clears teams. The mode and its start fields use the match terrain
grid to exclude missing and impassable cells. Choosing a map with fewer than
three eligible starts returns to two participants. Preview markers and
two-participant start fields retain the authored waypoints. The match
loader also checks yard space before starting. These controls use the native setup flow. Original
multiplayer mode placement and appearance have not been calibrated.

Setup reserves explicit starts by cell (#754). Once one participant selects
a start, every waypoint number for that cell is unavailable to the other
participants. An unclaimed cell can still be selected by any of its authored
numbers. Free For All counts distinct passable cells when offering the mode,
and keeps each eligible number selectable (#781). Enabling the mode retains a
valid selection even when another number shares the cell. If a map change
makes retained choices share a cell, the first participant keeps the choice
and later participants return to Auto. The map preview keeps the authored
numbers.

Two-player Auto starts skip malformed packed cells just as the preview
does (#862). Earlier matches whose setup depended on a wrapped cell may
report a setup mismatch when opened. Start a fresh match from the corrected
map for those cases. Authored checks retain byte-for-byte reload with valid
starts and verify the existing mismatch diagnostic for the old layout.

Two-player Auto uses the same numbered `[Waypoints]` entries as the preview
(#865). It visits keys 0 through 7 in order and uses the last definition of
each key. A final invalid value omits that start. Spelling a key as `01`
does not create another start. Earlier saves whose generated positions
depended on ignored entries report a setup mismatch if that setup changes.
Matches with the same effective starting cells keep their save compatibility.

With both participants set to Auto, the computer uses the next waypoint
whose cell differs from the human's start (#873). Aliases alone count as
one available start and use the existing single-start setup. The preview
keeps all authored waypoint numbers. An older save can still recover the
shared-cell layout if that setup matches its stored fingerprint. Restarting
builds a new match with distinct starts where available.

The new app envelope records the shared-force profile and explicit overrides.
Versions 1/2 reconstruct their old three-guard setup; details and limits are in
[save.md](save.md). The actual-handler test
`retail_skirmish_settings_start_save_restore_and_restart_both_participants`
checks 5000 credits and six units per owner through Start, saved loading,
malformed-option recovery, restart and front-menu return. With calibrated
vehicle timing (#933), the custom match retains tick-1 hash `9db0295ad8f0ab22`
through save/load and restart. A fresh three-guard EB1 match with seed 42
has tick-1 hash `8b8f2f7caffd94b3`. Restoring unscaled rates gives
`b4b2fe2ce34ce347`. Removing just the turn rates reproduces
the earlier hash `ad0139528708af48` (#885). The test checks exact save bytes across
loading that profile, along with participant and state-hash checks. Before
#703 added exploration, the respective hashes were `b3b7b060c10d0b7d` and
`4601c68d2468f7dc` (#370).

The three participant integration checks use the shared `OPENYR_GAMEDIR`
lookup (#608). They cover retail countries, starting forces, AI production,
Short Game and version-4 save reconstruction. An invalid override fails at
directory validation, and an empty directory fails on the required rules or
map. An unset override keeps the optional standard home install.

The earlier fresh-state hash `57dac47c915b074a` predates the map structure
health and map unit heading corrections (#348, #353). Comparing the same
retail input at `76bdc0d` and `089267c` finds exactly 44 changed scalar fields:
41 structure maximum-health values, one zero-fraction structure's current
health (3 becomes 1), and two map unit headings (128 becomes 0 or 160).
Restoring those old initialization assumptions reproduces the earlier hash
exactly. This is a fresh-construction baseline change, not a save migration.
Affected old app setup keys remain rejected; raw simulation snapshots retain
their saved authoritative values as described in [save.md](save.md).
