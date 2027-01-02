# Rules data: rulesmd.ini / artmd.ini semantics

`crates/yr-rules` turns the merged INIs into typed technos, weapons, warheads
and projectiles (`Rules::load`). `mix-dump rules <gamedir> [ID...]` prints the
summary and issue report, or a fully resolved unit: display name, stats,
weapon chain with damage per armor type, art files with their archive, and
the raw INI lines. Menu loads stop a rules, art or tileset parse after every
64 lines and return no file. With both INIs in memory, typed loading checks
before every 64th entry in each registry list (#785). A cancelled conversion
returns no rules. The order of entries and format checks stay the same
(`docs/formats/loading-screen.md`).
Layering installed patches and map overrides checks Cancel after each
batch of 64 sections or entries (#818). A cancelled merge returns no
combined INI. Session and radar colors reuse the loaded rules.

## INI parsing rules

| Rule | Evidence |
|---|---|
| A section name runs to the first `]`; text after it is ignored | Retail `rulesmd.ini` line 27538: `[MirageWH]	// Supposed to be a heat ray.` Treating the header as invalid merged MirageWH's keys into `[LUNARWH]`, overwriting its `Verses`, and left the Mirage Tank's weapon without a warhead. Matches the loader behaviour in EA's GPL C&C source release. |
| `;` starts a comment anywhere on a line | retail headers like `[DISK];gs changed to K...` |
| Repeated sections merge | standard; maps rely on it |
| A repeated key: the **last** value wins | Ares added `+=` list syntax because reused list indices overwrite earlier entries. Not yet verified against the oracle. With the MirageWH fix, retail has one conflicting repeat: `[CRNeutronRifle] Report=` (empty, then `ChronoLegionAttack`). |
| Booleans are decided by the first character: `Y`/`T`/`1` true, `N`/`F`/`0` false | Westwood convention; `yes`, `true`, `1` all appear in retail |
| Enum values are case-insensitive | retail uses `Armor=Plate` beside `Armor=plate` |
| `none` means no reference | `Primary=none` |

## Vehicle movement (#885 to #888)

On the local installation, `mix-dump vfs <gamedir> rulesmd.ini` resolves
`RULESMD.INI` from `EXPANDMD01.MIX`. The field description identifies `ROT`
as a turn rate. `mix-dump rules <gamedir> MTNK HTNK CMIN E1` reports
`ROT=5` for the first three types and no rate for `E1`. Their `Speed` values
are 7, 6, 4 and 4 respectively. The data alone does not establish turn
duration or when translation begins.

An offline skirmish on The Alamo at the installed speed setting 5 gave
a reference for one Speed 7, ROT 5 vehicle (#933). In a fixed-camera
window recording, the return order line appeared at 7.50 s. The selected
health bar first moved at 8.00 s and stopped at 9.05 s. Its centre went
from x=590 to x=290 at constant y. The outbound leg took about 1.07 s.
Both legs crossed the same flat field. The measurement uses visible
feedback, with about one frame of uncertainty at each boundary. It
does not establish a universal formula or a mapping for every game speed.

The same recording shows the countdown falling from 05:17 to 04:42 over
8.5 seconds, sampled every half second (#951). That is approximately four
game seconds per wall second. With 15 rule ticks per game second, OpenYR
uses 60 ticks per second as the new Very Fast default. This estimates one
setting. The recording cannot establish the exact engine tick rate.

[Eleven later reversals](https://github.com/johnnyhuy/openyr/issues/1761#issuecomment-8225709299)
on the same five-cell route had a median of 420 ms from visible order
feedback to the first movement of the health bar, then 1,070 ms to
arrival. The time to first movement ranged from 400 to 1,240 ms. Two
passes on the same recording agreed on the events. These are visible
intervals. They do not directly measure the internal turn rate.

New matches use five heading units per tick for ground-model driving
at ROT 5 (#1761). A half turn takes 26 ticks. At 100 Hz the authored van on the
flat route started moving after a median 420 ms across 16 reversals,
down from 525 ms. Travel took 1,070 ms with either setting. The input
phase was fixed and eight trips in each set used extra redraws before
release. The measurement covers one speed and turn rate on one vehicle.
Other locomotors at ROT 5 follow the same model without their own
timing. Other speeds, partial turns and bends at ROT 5 still need
independent timing.

Older field saves retain four units per tick at ROT 5, including on
restart. Factory exits and transport unloading keep the earlier rate.
Other positive tracked rates scale by 4/5, rounded to the nearest
step and capped at a half turn. Stored distance scales by 4/25 before
terrain modifiers. At Speed 7 that gives 29 leptons per tick. Other
locomotors and zero rates use a quarter of the stored distance to
approximate their previous real-time travel. Those speeds still need
measurements. The shorter arc wins, with ties clockwise.
Travel begins on alignment. The same simulation steps apply to every
preset, so a slower preset stretches the entire match.

The display uses the same clockwise tie when a single tick changes the
hull or weapon heading by exactly 128 steps (#1561). A signed byte used
to reverse that turn. The authored test switches targets from west to
east between shots. Halfway through tick 4, the hull or turret points
north. Its frame and clickable pixels match a direct aim north. Eight
slower steering steps trace the same headings. This checks consistency
within OpenYR. The original game's intermediate poses remain unmeasured.

In the five-diagonal-cell fixture, the first movement occurs at step 26
and arrival at step 89. Field matches started before #1761 give steps 32
and 95. The previous calibration (#933) used 16 heading steps and 112
leptons per tick at Normal, giving steps 8 and 24. Older saves keep
their own turn and travel budgets.

In an offline skirmish a Flak Track drove right, then received a
leftward order and Stop about 0.15 seconds apart (#1261). The hull
was partway through the turn in the first screenshot after Stop. It
faced left in the next one without changing position. At ROT 1 the same
test showed two intermediate headings and a stationary selection bar.

At the slower rate, replacing the destination about 0.59 seconds into
a reversal left the order line pointing right. The hull kept turning
left before turning back and driving right. The audio trace contained
two replies and [one engine start](audio.md#unit-movement-932).

In field matches, a ground vehicle finishes an active steering turn
towards its current waypoint. Stop clears the route immediately. A new
move replaces the destination but cannot turn the hull twice in a
single tick. An order cancelled before the first steering step leaves
no turn to finish. Deployment, unloading and weapon aim have their own
heading rules. Only the Flak Track was measured in these trials.

The live window blends positions and short heading arcs between consecutive
visible poses (#934). Point selection, box selection and camera follow use
the displayed position. A skipped tick, a jump over two cells on either
axis or a newly seen unit starts at the current pose. Headless output uses
the exact tick. Rendering does not advance the simulation.

In a field match, a single lepton left after a waypoint cannot advance
both axes of a diagonal (#1573). The unit has already moved this tick,
so it stops at the centre until the next tick. A full tick with a budget
of one lepton still makes progress. Straight cardinal moves can use a
spare lepton and the next cell still has to be free.

In the authored test, a budget of 24 leptons advances 16 on each axis.
At the first centre, step 16, the old route went one lepton farther on
x and changed heading from 32 to 31 on the next step. The updated
route matches direct travel for all 48 steps. A second check compares
the displayed vehicle and click map with one move order per step.
All 22 views agree. These are internal checks of a straight path.
This speed has no independent timing measurement.

A field move on a straight diagonal now projects its speed onto both
axes once per tick (#1594). Rounding the distance to a centre and then
projecting the remainder separately lost one lepton per axis on step 39
of the five-cell drive. The vehicle reached 779 instead of 780. By step
64 it had travelled 1,277 of 1,280 leptons and needed an extra tick.

For a 29-lepton budget, 20 on each axis fits and 21 does not. The 64
equal steps include the first movement at step 26 of the reversal and
the last at step 89. Older field matches use steps 32 to 95. The 63
intervals from first motion to arrival take 1.05 seconds at 60 Hz. The
recording above cannot distinguish a single tick reliably. The per-step
distances come from OpenYR's model.

The simulation applies the terrain fraction to the projected stride and
checks the next waypoint before spending any remainder. A speed change
uses the remaining distance at the new rate. A one-lepton budget and
strides long enough to cross a whole diagonal tile retain the previous
distance calculation. No carry survives the tick or needs saving.

New sessions carry unused movement through straight waypoints, checking
occupancy and rescaling the remainder at each new centre for terrain speed.
A bend waits for the next tick. The last segment aims at the requested
sub-cell position, even when the destination is in the current cell.
An amended move order discards the old route. Repeating an identical
order preserves progress and the wait for a blocked cell.

A tracked vehicle on a regular field move or an unopposed attack-move
holds its course to the next waypoint (#1571, #1577). Each step rounds
the two axes separately. When this changes the bearing to the same
waypoint, the next step keeps the hull heading. Stop, a different
destination or a new waypoint requires a fresh alignment. Attack-move
still checks for hostiles before every step. Tracked miners can keep
the same heading on a trip to ore or to a refinery (#1587).

The authored test starts with a 16-lepton eastbound step at ROT 5 and
redirects south to a cell centre. The remaining vector shrinks from
(-16, 256) to (-1, 1). The latter points along heading 160. Turning
from 131 to 160 used to cost seven stationary ticks. The simulation now
finishes on tick 36, including after a tick 35 reload. The display test
has one extra setup tick. From tick 37 the image and click map match
a vehicle parked at heading 131. The attack-move test compares both
half and whole ticks from 30 to 45 with a regular move. Before #1577
the first difference appeared halfway through tick 37. A separate
check puts an enemy in range on the last step. The vehicle stops and
fires instead of travelling the remaining distance.

Repeating an attack-move to the same point during travel keeps the
route and any wait for another unit (#1589). In a field match the
unit still checks for enemies each tick. A new destination starts a
fresh wait. A route used to chase an enemy belongs to that pursuit.

In the authored test a friendly vehicle holds (4, 5) on the way from
(3, 5) to (7, 5). After ten blocked ticks the route goes via (4, 4).
A repeat on tick 13 used to discard the detour and delay arrival from
tick 121 to 131. Repeating every ten ticks kept the vehicle at its
start through tick 172. Both orders now match a single click through
arrival on tick 121. The display test starts one tick later and checks
the hull and pick map at half and whole ticks from 12 through 122.

Before spending movement on a saved path, field units check the next
step against the current terrain, including both sides of a diagonal
(#1590). A new foundation can block that step even when there is
distance left after reaching a waypoint. Drop the path, keep the order
and plan again next tick. In the same four-cell corridor, a building
placed at (5, 5) on tick 3 used to overlap the vehicle on tick 25.
The unit now goes around it, or stops at (4, 5) if a wall seals the map.

During pursuit (#1581), recalculate the destination from the target
each tick. Keep the course only to the same waypoint. Repeating an
attack against the same target leaves that step intact. A blocked
cell, a new waypoint or a shot ends it. A vehicle that fires after
moving uses the latest target bearing. It can turn again on the next
tick if the target retreats.

In the same redirect test, put the target four cells south and give
the pursuer a two-cell range. Turning towards the tiny remainder and
back again used to delay the first shot until tick 66. The pursuer
now crosses the first centre on tick 36 and fires on tick 52. In
the display test the first shot moves from tick 67 to tick 53.
All 72 half and whole tick views match a regular move to firing range,
including the clickable hull.

Removing a target from the field can leave no death event (#1582).
In a field match, release the missing target and its route before
acquisition. An existing guard order can resume or find another
hostile on that tick. The authored test removes the target on tick 36.

On the same route, a tracked miner holds its heading to the next
waypoint while its path ends at the deposit or the chosen docking cell.
A different route, an obstruction or Stop interrupts the approach. A
miner starts work on entering the destination cell, so the Move control
stops at that boundary. Both trips begin work on simulation tick 45,
previously 59. The first load arrives on tick 66 and the refinery pays
on tick 76. The loading and unloading timers are unchanged.

In the display test, the miner used to differ from the move control
halfway through tick 37 by 682 pixels and 92 pick IDs. All 56 samples
from ticks 34 to 61 now agree. The display test starts one tick later.

This tests continuity within OpenYR.
The exact timing of this manoeuvre in the original remains unmeasured.

## Driving over infantry (#1783)

The installed rules set `Crusher=yes` on 29 vehicle types. Seventeen of
the 65 infantry types set `Crushable=no`, including the Tesla Trooper,
Desolator, Chrono Legionnaire and Tanya. Five set it to yes and 43 have
no entry, among them the Conscript. GGI alone sets `DeployedCrushable`,
to no. `CrushSound` is `InfantrySquish` on 56 infantry types.

A comment in the rules file gives the default of `Crushable` as no.
OpenYR treats infantry without an entry as crushable, because that is how
players describe the game. A [unit guide](https://planetcnc.gamespy.com/View5307.html?game=5&id=44&view=Strategies.Detail)
recommends Grizzlies for squashing Conscripts, as with most infantry. The
[manual text](https://cnc.fandom.com/wiki/Tesla_trooper_(Red_Alert_2)) lists
immunity to enemy tanks as a strength of the Tesla Trooper. Seventeen
explicit refusals would also be redundant if the default were no. This has
not been checked in the original game.

In a new match a crusher on the ground drives through crushable enemy
infantry without waiting or planning a way around them. Everyone in the
tile that the hull centre enters dies on that tick. No weapon fires. The
victim leaves through the same removal as other deaths, which clears
selection and any attack on it. It cannot act later in the tick. A second
vehicle arriving on that tick finds the tile already taken.

Own and neutral units, uncrushable infantry and vehicles hold their tile
as before, and one of them protects an enemy sharing it. A GGI holds it
once deployment has finished, not while setting up or packing. A soldier
taking the first step out of a barracks or transport also holds the
reserved tile. Neutral vehicles crush nobody. Aircraft and flying
infantry are unaffected.

Tiles already decide which units block each other, so they also decide
contact. The original contact distance is unmeasured. Infantry in the
corner of a tile can die before the hull visibly reaches them. Protection
during deployment and while leaving a host are assumptions as well.

A new match stores the resolved types. A save without that table keeps
the earlier waiting and detours, its state hash and its bytes, including
after a restart.

`CrushSound` plays from the point of contact and replaces `DieSound`. An
empty value is silent, and a type without the key keeps its ordinary death
sound. Whether the original plays both is unmeasured. No sequence or
animation in the installed art is named for a crushed soldier.
`CrushWarhead` selects ordinary infantry death 2, but its comments describe
a warhead for absolute damage throughout the code. OpenYR leaves no body.

### Omni crushers (#1792)

The Battle Fortress is the installed type with `OmniCrusher=yes`. The
installed rules describe it as overriding `Crushable=no` and give the
`OmniCrushResistant` key precedence over it. In new matches, tracked omni
crushers also drive through hostile ground vehicles and non-resistant
infantry. The same rule applies to choosing a route, reserving group stops
and entering a tile. The simulator uses the existing death and passenger
escape paths. A vehicle contact uses the crusher's `CrushSound` at the
victim's position. Infantry keep their own contact sound. The model uses
the same contact tile as ordinary crushing. The original contact distance,
passenger outcomes and vehicle sound have not been checked.

The save stores a separate optional omni profile. Matches saved without it
keep their previous routes, hashes and save bytes, including ordinary
infantry crushing if it was enabled. Restarting a match carries both
profile switches independently.

[Fences and walls](#driving-over-fences-and-walls-1792) have their own
section. These parts are still tracked in #1792.
- Computer players choosing to crush (`AutoCrush` and `Crush=1.8`). Their
  vehicles only crush infantry on a route they already follow.
- Infantry moving out of the way. `PlayerScatter=no` suggests that a
  player's own units stay put.

## Death explosions (#1788)

The installed rules set `Explodes=yes` on the terrorist, demolition truck,
nuclear reactor, oil derrick, YAPPPT, three barrel types and the three
construction yards. The terrorist, truck, reactor, derrick, YAPPPT and
barrels also name a `DeathWeapon`. Ivan, the Apocalypse and the yards set
`Explodes=yes` without one. FV, DISK, BPLN and SPYP name a death weapon
without `Explodes`. `[CombatDamage]` sets `DeathWeapon=DefaultDeathWeapon`,
whose section has `Warhead=DeathWH` and no `Damage`.

[ModEnc Explodes](https://modenc.renegadeprojects.com/Explodes) says that
when a unit with `Explodes=yes` is destroyed, it fires its death weapon,
or its current primary if none is named, or the combat-damage default.
[ModEnc DeathWeapon](https://modenc.renegadeprojects.com/DeathWeapon) says
the flag applies when `Explodes=yes` or the current primary has
`Suicide=yes`. OpenYR applies a named death weapon when `Explodes=yes` on
ordinary destruction, and handles `Suicide=yes` weapons directly on firing so
a unit with both flags never detonates twice (#1814). The primary-weapon and
default-weapon `Explodes=yes` cases stay open, except for the
[Crazy Ivan](#c4-and-crazy-ivan-1849).

In a new match a unit or building with both flags deals that weapon's
damage at the point of death when hit points reach zero. The damage uses
the same warhead falloff as a travelling round, after scaling the weapon
damage by `DeathWeaponDamageModifier` (default 1). Retail
`BarrelExplosion` has no `Range` and an invisible projectile, so the
profile does not go through the firing-weapon loader. Selling, capture,
undeploy, packing, boarding, garrison entry and map removal do not
explode. A crushed terrorist still dies through the ordinary removal, so
it explodes at the end of that tick. That is an assumption. A passenger or
occupant that dies because its transport or building left it nowhere to
stand does not explode.

Explosions resolve once per tick after combat, in object-id order. A
victim killed by an explosion waits until the next tick, so a chain can
be saved in the middle and each object still explodes once. Its burst is
drawn when it dies, one tick before its damage lands. The original chain
timing is unmeasured.

`apply_blast` already damages every nearby live object, including allies.
Retail barrel and oil warheads omit `AffectsAllies`. Only `PsiPulse` and
`SuperPsiPulse` set it to no. [ModEnc AffectsAllies](https://modenc.renegadeprojects.com/AffectsAllies)
defaults the flag to yes.

A barrel today plays `Explosion=BRRLEXP2` on death. It has no `DieSound`.
`BarrelExplosion` names `Anim=RING1` and no `Report`, and `OilExplosionWH`
names no `AnimList`. OpenYR keeps the type explosion for barrels and also
plays the death-weapon warhead's `AnimList` (and its `Report`) when present,
such as `MININUKE` (`ExplosionBarrel`) for a shot Terrorist and `DEMTEXP` for
a shot Demolition Truck.

A new match stores the resolved types. A save without that table keeps
silent deaths, its state hash and its bytes, including after a restart.
A chain still in the queue is saved with the table.

These parts are not modelled.

- `Explodes=yes` without a `DeathWeapon`, other than on a Crazy Ivan.
- `DeathWeapon` without `Explodes`.
- Radiation from `RadLevel` is handled in new matches; see
  [radiation and the Desolator](#radiation-and-the-desolator-1853).

## Attack-move pursuit (#1886)

An attack-move in a new match drops its target at the first targeting step
after the target leaves the selected weapon's range. The unit can acquire
another eligible target in range or resume its saved destination. Direct
attack orders and idle defence retain their pursuit rules.

For a jumping hunter, a secondary weapon with `NeverUse=yes` can extend
this limit for both acquisition and pursuit. Only the active weapon
fires, using its own range. The extended idle guard radius still applies
to idle acquisition. This use of the scanner follows its rules description.
The original game's exact pursuit behavior remains unmeasured.

[ModEnc on NeverUse](https://modenc2.markjfox.net/NeverUse)

## Suicide weapons and target discipline (#1814)

Four weapons in the installed `rulesmd.ini` set `Suicide=yes`: `TerrorBomb`
(`TERROR`), `Demobomb` (`DTRUCK`), `CRTerrorBomb` (`FV` `Weapon12` for
`IFVMode=11`) and `CRNuke` (`FV` `Weapon8`). All four use invisible instant
projectiles (`Invisible` or `InvisibleLow`) with positive `CellSpread`
warheads (`TerrorBombWH`, `DemobombWH`, `CRNUKEWH`) that omit `AffectsAllies`
(defaulting to yes).

In a new match, firing a `Suicide=yes` weapon deals its direct hit and area
falloff once, destroys the firer on the same tick without queueing its
`DeathWeapon` a second time, and kills any passenger carried by a suicide
transport instead of releasing it. Range to multi-cell buildings is measured
to the nearest footprint edge so short-range bombers (`Range=1` and
`Range=1.5`) can detonate beside any structure. `Command::AttackGround`
(issued by `Ctrl` plus left-click on bare ground or on the bomber itself)
drives a suicide unit into range of a ground point and detonates there.

`CanPassiveAquire=no` prevents idle and attack-move target acquisition in new
matches, and a unit currently armed with a `Suicide=yes` weapon (including an
Allied IFV carrying a Terrorist) also suppresses passive acquisition.
`CanRetaliate` and `FireInTransport=no` are parsed in `yr-rules` and have no
effect yet, because no unit retaliates when hit and there are no open-topped
transports. `RadLevel` creates radiation sites in new matches; see
[radiation and the Desolator](#radiation-and-the-desolator-1853).
None of these interactions have been compared with a running copy of the
original game.

## Ground force-fire (#1867)

In new matches, Ctrl-click on bare ground gives each selected armed unit
a fixed target at the centre of the tile if its weapon can fire there.
Use the weapon selected for that terrain, keep its minimum range, and
approach until the point comes into range. A shot retains that point
while it travels, even if another unit moves across it. Existing area
damage applies around the point without a direct target. Gunfire,
projectile motion and impact effects use the usual shot events.

The order continues until it is replaced, stopped or becomes invalid.
Ordinary weapons cannot force-fire on their own unit. Attack Dogs, Terror
Drones, Crazy Ivans and Engineers refuse bare ground, because a leap or a
bomb needs somebody to land on. Earlier matches keep their previous ground-order rules. The original game's order duration
and retail missile presentation remain unmeasured.

## Unit ranks (#1785)

`[General]` sets `VeteranRatio=3.0` and `VeteranCap=2`. Its comments say a
unit must destroy this multiple of its own value to become a veteran, per
level, and that the cap is the highest level it can reach. `Trainable`
decides whether a type can be promoted. Its comment gives a default of yes
for units and no for buildings. The deployed Slave Miner (`YAREFN`) is the
only installed building that sets it to yes.

In a new match a unit collects the `Cost` of everything it destroys that
is not its owner's. It becomes a veteran once that is more than three times
its own `Cost`, and elite at more than six times. Seven Conscripts promote
a GI and 13 make it elite. A Grizzly needs 22 and 43. A rank shows a
marker, gives the bonuses described below and hands an elite its elite
weapons. Local promotions play the configured [promotion cue](audio.md#promotion-sounds-1785).

The credit goes to whoever fired the hit that emptied the victim's health.
A blast pays for each victim. A launcher earns the kills of its missiles,
a gunner vehicle earns instead of its passenger, and a soldier at a window
earns for themselves. A vehicle earns the infantry it drives over. A shot
that lands after its shooter has gone pays nobody, and nor does an
explosion on death. Types with `Insignificant` or `DontScore` pay nothing,
which covers walls, slaves, missiles and most civilian objects. The total
follows a unit into and out of buildings and transports, through repair,
and between the two forms of a vehicle that deploys.

Several details are assumptions that have not been checked in the original
game.

- Value means `Cost`, as [ModEnc describes it](https://modenc.renegadeprojects.com/VeteranRatio).
  A type without a positive cost neither pays nor ranks.
- The total has to exceed the multiple and neutral victims count, as
  ModEnc says on the same page. An owner's own victims pay nothing.
  ModEnc says they count for weapons with `Temporal=yes`, which OpenYR
  does not have yet.
- Progress past a threshold is kept, so one valuable victim can give both
  ranks at once. Counting stops when the highest rank is reached.
- A shot pays nobody if its vehicle deploys or packs up before it lands,
  because the new form has a new id. The deployed Slave Miner is the only
  installed type this could reach, and its gun hits at once.
- A promotion inside a building or transport applies at once. ModEnc says
  a garrisoned soldier is promoted [on leaving](https://modenc.renegadeprojects.com/Trainable).

`PIPS.SHP` holds the marker. Frame 14 is a single gold chevron and frame
15 is three on the same baseline. Both use only the gold palette entries
156 to 159. Of the other 19 frames one does the same, and it is a square
of two by two pixels. The [Ares documentation](https://ares-developers.github.io/Ares-docs/new/customizableinsignia.html)
also names the 15th and 16th frames of that file for veteran and elite.
Without the file OpenYR draws its own chevrons. The marker sits at the
lower right of the body and shows on every visible unit, including
enemies. Its distance from the body is an OpenYR choice.

A match stores one total per unit, and the rank follows from the resolved
rules saved beside it. A save without those rules counts no kills and
keeps its state hash and bytes, including after a restart.

### Rank bonuses

`VeteranAbilities` applies from veteran and `EliteAbilities` is added at
elite. The installed comment calls the second list cumulative with the
first. An ability in both applies once, as ModEnc says of
[each factor](https://modenc.renegadeprojects.com/VeteranCombat). A type
without a list gains nothing, because the comments give both lists a
default of none.

| Ability | Installed value | Effect in new matches |
| --- | --- | --- |
| `FIREPOWER` | `VeteranCombat=1.1` | multiplies the damage of every weapon |
| `STRONGER` | `VeteranArmor=1.5` | divides the damage of every hit |
| `FASTER` | `VeteranSpeed=1.2` | multiplies the top speed |
| `ROF` | `VeteranROF=0.6` | multiplies the ticks between shots |
| `SELF_HEAL` | `RepairRate=.016` | restores one hit point every 15 ticks |

A Grizzly lists `STRONGER,FIREPOWER,SIGHT,FASTER` and then
`SELF_HEAL,STRONGER,FIREPOWER,ROF`. Its shot does 65, 71 and 71 to heavy
armour as a rookie, veteran and elite. A Rhino's 90 takes 90, 60 and 60 from
it. It waits 60, 60 and 36 ticks between shots.

`SIGHT` does nothing. `VeteranSight=0.0` is commented as a multiplier, and
[ModEnc](https://modenc.renegadeprojects.com/VeteranSight) gives 0.0 the
special meaning of no impact. `SCATTER` is the only other installed keyword
and is not implemented. `CLOAK`, `TIBERIUM_PROOF`, `VEIN_PROOF`, `EXPLODES`,
`RADAR_INVISIBLE`, `SENSORS`, `FEARLESS`, `C4`, `TIBERIUM_HEAL`,
`GUARD_AREA` and `CRUSHER` appear in the comments and in no type. These and
unknown words are ignored.

Every bonus drops its fraction in one integer function. A value that was not
zero never becomes zero. The bonus multiplies the weapon's own damage first.
The warhead's percentage, any falloff and the victim's `STRONGER` follow in
that order, and each drops its own fraction. A speed is multiplied before
it is converted to leptons per tick.

A shot keeps the damage it was fired with. A promotion or the loss of the
shooter while it is in the air changes nothing, for the target or for
anyone in the area around it. Each round of a burst uses the rank at the
moment it leaves. A vehicle with a gunner uses its own rank, and a soldier
at a window or in a firing position uses theirs. The repair arm counts as a
weapon. Driving over infantry and exploding on death do not, though
`STRONGER` still divides the damage an explosion does.

Several details are assumptions that have not been checked in the original
game.

- ModEnc says `SELF_HEAL` has the effect of
  [`SelfHealing=yes`](https://modenc.renegadeprojects.com/SelfHealing),
  one hit point each time `RepairRate` minutes pass, up to full health in
  Yuri's Revenge. The installed comment on `SelfHealing` stops at half
  strength instead. New matches for #1853 and #1799 also heal field units
  whose type sets `SelfHealing=yes` regardless of rank on the same
  `RepairRate` clock without double-healing elites. `SelfHealUnitAmount=5`
  every 75 frames and `SelfHealInfantryAmount=20` every 50 are commented as
  belonging to the tech buildings, and `RepairStep=8` to structures and
  repair bays.
- `RepairRate` is 14.4 ticks and rounds up to 15, as it does for repairing
  a structure. All elite units heal on the same tick. A unit inside a
  building or transport does not heal.
- A hit of one point still does one to a `STRONGER` unit. ModEnc says
  decimals are dropped, which would give none. `MinDamage=1` supports one
  but is commented as obsolete.
- A soldier in a building gains bonuses at once when promoted there. ModEnc
  says promotion waits until they leave. Following that needs the rank they
  entered with, which cannot be worked out from the running total and would
  be another saved field.
- `ROF` shortens the weapon's delay but not the `SpawnRegenRate` of a
  missile. The missile takes longer to replace on every installed launcher,
  so `ROF` has no visible effect on them.
- A structure gains nothing. No installed structure lists an ability, and
  the deployed Slave Miner is the only one that can be promoted.

A match stores the resolved factors and lists with its ranks. A save from
before them keeps its markers and changes no numbers.

### Elite weapons

An elite in a new match fires `ElitePrimary`, `EliteSecondary` and
`EliteWeaponN` in place of the weapon in the same slot, and
`EliteOccupyWeapon` at a window. The comments in `rulesmd.ini` call
`ElitePrimary` the new primary weapon at elite status, with the usual one as
its default, and say the same of `EliteSecondary`. The other two follow
their names. A slot without an elite name keeps its weapon, and so do
rookies and veterans. Damage, warhead, range, minimum range, firing
interval, burst, projectile, area, choice of targets, report, muzzle flash
and trail all come from the weapon that fires. Rank bonuses are applied on
top of it.

| Type | Up to veteran | Elite |
| --- | --- | --- |
| `MTNK` | `105mm`, one shot of 65 every 60 ticks | `105mmE`, two of 65 every 50 |
| `APOC` | `120mmx`, two of 100 | `120mmxE`, four of 100 |
| `FV` empty | `HoverMissile`, two of 25 | `HoverMissileE`, four of 80 |
| `HTK` against aircraft | `FlakTrackAAGun`, range 10 | `FlakTrackAAGunE`, range 8 |
| `DESO` | `RadBeamWeapon`, 125 at range 6 | `RadBeamWeaponE`, 200 at range 8 |
| `VIRUS` | `Virusgun`, range 10 | `VirusgunE`, range 16 |
| `TANY` | `DoublePistols`, every 5 ticks | `DoublePistolsE`, every 10 |
| `E1` at a window | `UCPara`, 30 | `UCElitePara`, 40 |

`V3`, `DRED`, `BFRT`, `TERROR` and `YURI` are among the types that name no
elite weapon. The missiles that `V3`, `DRED` (also carried by `VLAD`) and
`BSUB` launch have elite values of their own. `V3RocketEliteDamage=400`,
`DMislEliteDamage=600`, `CMislEliteDamage=250` and a warhead for each apply
when the launcher is elite.

| Missile | Launchers | Damage | Elite damage | Warhead | Elite warhead |
| --- | --- | ---: | ---: | --- | --- |
| `V3ROCKET` | `V3` | 200 | 400 | `V3WH`, area 1, 25% edge | `V3EWH`, area 2, 50% edge |
| `DMISL` | `DRED`, `VLAD` | 300 | 600 | `DMISLWH`, area 1.5, 25% edge | `DMISLEWH`, area 3, 50% edge |
| `CMISL` | `BSUB` second weapon | 200 | 250 | `CMISLWH`, area 1.5, 25% edge | `CMISLEWH`, area 3, 50% edge |

`V3EWH` also changes `Verses` against two armours (from 90% to 80% and from
100% to 75%), and all three elite warheads use `AnimList=MININUKE`. With
the installed `FIREPOWER` factor 1.1 an elite `V3` does 440 at the centre
and 220 at the 2-cell edge, from a raw 400. The launcher's `ROF=150` drops
to 90 ticks for a veteran and an elite through `VeteranROF=0.6`, while the
400-tick `SpawnRegenRate` still sets the pace between missiles. `BSUB` keeps
its elite primary torpedo `BoomerTorpedoE`; only its second weapon gets the
elite `CMISL` payload (#1803).

OpenYR takes the launcher's rank when the shot leaves and stores the damage,
warhead and area with the missile. Promoting or destroying the launcher in
flight does not change it. This has not been compared with the original
game. A map can override only one elite key: a missing, non-positive,
out-of-range or unparseable elite damage falls back to the ordinary damage,
and a missing, undefined or invalid `Verses` elite warhead falls back to the
ordinary warhead, independently. Area damage reaches every ground unit of
any owner inside the circle, including the launcher's own side, and each
building is tested once at its nearest cell centre. The computer keeps the
same launcher range and target choice; the elite payload changes neither.
No interception of a missile in flight is modelled; destroying its target
removes the missile without a blast. Scorch marks are not drawn. A type with
only a secondary missile launcher is not supported.

New matches put the elite missile entries in the elite weapon table and mark
it as including missiles. If elite weapons are off and missiles are on, only
the missile payloads are included; elite weapon names such as `BSUB`'s
`BoomerTorpedoE` are not applied. A save from before this change omits the
marker, keeps every byte and hash, and fires ordinary missiles even when it
already has elite weapon entries such as `BSUB`'s torpedo. Restart keeps
that choice.

None of this has been compared with the original game. These are the
choices OpenYR makes where the installed files do not decide.

- `MGTK` names `EliteSecondary=MirageGunE` and has neither a `Secondary`
  nor an `ElitePrimary`. It keeps `MirageGun`. An elite name only replaces
  a weapon that the slot already has.
- An elite name that does not resolve, or that cannot do damage where the
  usual weapon can, leaves the usual weapon in place.
- A window uses `EliteOccupyWeapon`, then `ElitePrimary`, then
  `OccupyWeapon`, then the first weapon.
  [ModEnc](https://modenc.renegadeprojects.com/EliteOccupyWeapon) documents
  the first step. E1, E2 and INIT all name `EliteOccupyWeapon`.
- The shot that earns the rank is an ordinary one, and the wait after it
  does not change. The next shot is an elite one. A round in the air keeps
  the damage, warhead, area and flight it left with.
- A promotion during a burst finishes that burst with the elite weapon, up
  to the count of the elite weapon. The burst ends at once if that many
  rounds have gone, if the elite weapon hits at once or if the unit fires
  missiles from a rack.
- A vehicle with a gunner uses its own rank to choose between `WeaponN` and
  `EliteWeaponN`, not the rank of its passenger.
- Elite weapons leave from the usual firing point. The installed art gives
  `TTNK`, `YTNK` and `YAGGUN` an elite one, and each equals the usual one.
- No structure changes its weapon. `YAREFN` is the only installed structure
  that can be promoted.

`SHK` and `TTNK` use the `Electricbounce` projectile as elites, which names
a `ShrapnelWeapon` for its neighbours. Those split shots now fire as the
split shots section below describes (#1804).

### Charge turret weapons

`IsChargeTurret=yes` makes `Weapon1` the normal weapon and `EliteWeapon1`
the elite one, with no gunner and no passenger slot choice.
[ModEnc](https://modenc.renegadeprojects.com/IsChargeTurret) and
[`WeaponCount`](https://modenc.renegadeprojects.com/WeaponCount) describe
the switch. The installed `SREF` is the only type with it. It has
`WeaponCount=1`, `TurretCount=4` and no `Primary`, and names `Comet` and
`SuperComet`.

| Weapon | Damage | Reload | Range | Projectile | Warhead | Report |
| --- | --- | --- | --- | --- | --- | --- |
| `Comet` | 100 | 100 ticks | 10 cells | `LargeCometP` | `CometWH` | `PrismTankAttack` |
| `SuperComet` | 150 | 100 ticks | 10 cells | `SuperCometP` | `CometWH` | `PrismTankAttack` |

Both weapons are lasers on `Inviso=yes` projectiles, so OpenYR treats the shot
as an instant hit with no flight body and draws its beam. `CometWH` has no
`CellSpread`, so a shot hurts only its target and has no friendly fire.
Neither weapon has a `MinimumRange`. `Verses` in `CometWH` still selects the damage per armour
class. The installed art gives `SREF` only `Weapon1FLH=48,0,184`, which is
the muzzle for both ranks. Rank bonuses apply on top of the weapon.
`SREF` has `FIREPOWER` in both `VeteranAbilities` and `EliteAbilities`, and
`ROF` only in the second. With the installed bonuses a veteran does 110 damage
every 100 ticks, and an elite 165 every 60. The table above is the raw weapon
data.

Only a vehicle without `Gunner=yes` whose `Weapon1` does damage gets a charge
turret weapon. Any other type goes on as it did before, and so does one with a
`Primary` and no usable `Weapon1`. No installed type is like that, and these
are OpenYR choices.

A new match stores each charge turret kind and its `Weapon1` in the
simulation after the setup fingerprint. The vehicles fire from that table and
carry no weapon of their own, so the catalogue, the starting units and the
fingerprint are the same as before. `EliteWeapon1` comes from the first
numbered slot of the elite table. The tables for minimum range, bursts, target
permissions and area damage already cover numbered slots.

Older saves have no such table and keep their unarmed `SREF` units. Their
bytes, hash and setup fingerprint do not change. Restarting an older match keeps it
without the table. A Prism Tank built later in an older match also stays
unarmed, so the match keeps one rule set throughout. This is an OpenYR
choice where the original game has not been observed.

The turret models stepping over the reload are drawing only and are
described in [charge turret models](vxl.md#charge-turret-models-1807).
`Sim::unit_reload` exposes the current weapon's reload length with rank
bonuses and an elite weapon applied, without changing saves, hashes or
events. An older match without the table has no reload for drawing, so
its vehicles keep the plain turret.

None of this has been compared with the original game for firing timing,
beam visuals, turret stepping or the step boundaries. The values above
come from the installed rules and art files.

### Split shots

A projectile can name a `ShrapnelWeapon` and a `ShrapnelCount`. When a
shot with one lands, the split weapon fires from the point of impact.
ModEnc describes this on its `ShrapnelWeapon` and `ShrapnelCount` pages,
and the split shots here follow that description where it speaks.

The installed pairs are `LargeCometP` to `CometFragment` (5 shots, 30
damage, 3 cells), `SuperCometP` to `SuperCometFragment` (5, 50, 5),
`SuperSmallCometP` to `CometFragment` (3, 30, 3) and `Electricbounce` to
`TeslaFragment` (2, 30, 3). An elite Prism Tank therefore splits twice.
`BlimpBombPE` also names `SuperCometFragment` with a count of 8, but no
installed weapon fires that projectile. Both Kirov bomb weapons use
`BlimpBombP`, which names no split weapon, so nothing in a new match can
drop `BlimpBombPE` today and a unit test covers it instead.

A hit splits only when the ground of the cell it hit holds infantry or
a vehicle, and only when the point of impact is not inside a structure.
A unit standing on a structure's own cell therefore splits nothing, and
bare ground never splits. The simulation keeps no trees, and a wall is
an overlay rather than an object, so neither triggers a split and
neither takes damage from one. That is a gap against the pages, which
count terrain objects. A shot at something in the air is judged by the
ground below it, and the same will hold for bridges if bridges gain a
ground layer. An aircraft in flight triggers nothing by itself.

Each split shot takes a different object of a house that is not the
firer's, structures included, nearest cells first, inside the split
weapon's `Range`. The neutral house counts as a different house, so its
objects are chosen. A garrisoned building is judged by the controller
the firer can see, the same way ordinary targeting judges it, so a
house held by the firer's own side is skipped. Nothing in the air is
chosen. The pages count an aircraft standing on its pad and a soldier
falling from a bridge or a dropped paratrooper as targets, and OpenYR
cannot tell any of those apart from flight, so it leaves every aircraft
out. Armour and `Immune=yes` do not affect the choice, and allied
objects are never chosen. With `Range` of one cell or less no
objects are taken at all. Shots left over land on random cells in the 5
by 5 area around the impact, whether or not an ally stands there. That
they hurt nothing, even a unit standing on the cell, is an OpenYR
choice, because the pages only say that allies are not checked for. A
count of 0 fires once per object in range, and a missing count is 0 as
well. A negative count fires that many less the distance in cells from
the firer, or 3 when the firer can no longer be found. The distance is
the larger of the two axis distances between the two cells.

A parent warhead with `MindControl`, `IvanBomb`, `BombDisarm`,
`ElectricAssault`, `DirectRocker`, `Parasite`, `Temporal`,
`IsLocomotor`, `Airstrike`, `MakesDisguise` or `NukeMaker` never splits.
`DirectRocker` blocks only when the object hit is a vehicle, which
OpenYR reads as a tracked or ship locomotor.

The pages do not say which object in the first cell is taken, whether
the object that was hit can be chosen again, whether a structure on
several cells can be taken twice, or how the random cells are drawn.
OpenYR visits cells in expanding
square rings, by row and column inside a ring, with the lower id first
in a shared cell. The hit object can be chosen again. A structure is
chosen once however many cells it covers. A random cell costs one draw
from the match's scenario stream, indexed into the 25 cells by row.
Only left over shots draw, so a match where nothing splits draws exactly
as before.

Split shots apply at once on the tick the parent lands, even when the
split weapon's own projectile would travel. They deal direct damage
only, at the damage the firer's rank gives the split weapon, the same
boost the parent weapon got. The split warhead's `CellSpread` does not
apply. Units inside a transport or a garrisoned building are not on
the ground and cannot be chosen. A unit walking out of a factory stands
on the ground and can be. A shielded building can be chosen and then
takes no damage, as with any other hit. Later volleys in the same tick
see the damage and the dead of the volleys before them, and skip
anything already dead when they choose. A candidate chosen while alive
still draws a beam if an earlier shot in its own volley killed it, and
takes no further damage.

Kills, experience and any computer reaction belong to the unit that
fired, because split hits keep the firer's name and the dead are
credited before they are removed, including a firer that died on the
same tick. The computer picks its targets from weapon tables that do
not change here, so its choices do not change.

Rules can name a weapon that splits into itself or ask for two billion
shots. A match resolves the whole chain once at its start and caps it
at 4 generations, 64 split shots per parent shot and 1024 per tick.
Shots past a cap are dropped without a beam, damage or a random draw,
in a fixed order that depends only on the match. One elite Prism Tank
volley makes 21 beams, so ten of them pass the 256 beam cap in the
renderer. The oldest beams are dropped first, as the weapon beams
section of the effects notes describes.

A new match stores the resolved split plans after the setup
fingerprint, keyed by the parent weapon. A save without them loads with
the same bytes and hash and never splits, also after a restart, because
the restart reads the saved profile back. Split plans are presentation
free. They add no weapon to any type, so sight, targeting and the setup
fingerprint do not change. A save whose table the rules cannot make is
refused at load. A shot in flight whose weapon can split carries its
firer's house, so it still skips its own side after the firer dies. No
other shot carries one, which keeps the bytes and hash of older matches,
and a save that says otherwise is refused. The state hash covers the
whole split table and the weapon and house of each of those shots.

None of this has been compared with the original game. The trigger
layer, the choice order, the reuse of the hit object, the single shot
per structure, the random cell draw, the instant application and the
caps are OpenYR choices on points the pages leave open.

### Gattling stages

In a new match a vehicle or structure with `IsGattling=yes` speeds up while
it fires and slows down when it stops. `YTNK` and `YAGGUN` are the installed
ones, and both read the same stage table in the simulation (#1808). The
cannon has no `Primary`, so a structure only fires this way when the match
gave it a gattling gun. A match saved before that has no such gun, keeps
every byte and hash, and leaves the cannon silent, on load and on restart.
A match with gattling tanks and no cannon gun does not gain one either.

`WeaponStages` says how many stages there are. Each has two numbered
weapons. The odd one is for the ground and the even one for aircraft. A
timer decides which stage is in use.

| `YTNK` | Up to veteran | Elite |
| --- | --- | --- |
| Stage 1 ends | `Stage1=200` | `EliteStage1=100` |
| Stage 2 ends | `Stage2=400` | `EliteStage2=200` |
| Timer stops | `Stage3=600` | `EliteStage3=300` |
| Ground, by stage | 25 every 16 ticks, warheads `GattWH`, `SA`, `SSA` | the same |
| Air, by stage | 25 every 16, 30 every 8, 40 every 4 | 25 every 16, 8, 4 |

| `YAGGUN` | Every rank |
| --- | --- |
| Stage ends | `Stage1=200`, `Stage2=400`, `Stage3=600` |
| Ground, by stage | `AGGattling`, `AGGattling2`, `AGGattling3`, 25 every 16 ticks, range 6 |
| Air, by stage | `AAGattCann`, `AAGattCann2`, `AAGattCann3`, 30 every 16, 8 and 4 ticks, range 12 |
| Rates | `RateUp=1`, `RateDown=50`, `Powered=yes` at `Power=-50` |

The three air weapons are the cannon's own. They were read from the
installed file with `mix-dump rules`. In the air only the reload changes.

On the ground only the warhead changes. A heavily armoured target takes 10,
25 and 40 percent. Every stage weapon in these tables has `Burst=2`, but
OpenYR fires one round at a time from a weapon that hits at once.

ModEnc's [system page](https://modenc.renegadeprojects.com/Gattling_Weapon_System)
and its pages for [IsGattling](https://modenc.renegadeprojects.com/IsGattling),
[WeaponStages](https://modenc.renegadeprojects.com/WeaponStages),
[StageX](https://modenc.renegadeprojects.com/StageX),
[EliteStageX](https://modenc.renegadeprojects.com/EliteStageX),
[RateUp](https://modenc.renegadeprojects.com/RateUp) and
[RateDown](https://modenc.renegadeprojects.com/RateDown) give these rules,
read on 31 December 2026. The comments beside `YTNK` in `rulesmd.ini` agree
where they overlap.

- The timer rises by `RateUp` on each frame of firing and falls by
  `RateDown` on each other frame. `RateDown=0` resets it at once.
- `StageN` is the timer value at which stage N ends, not its length. The end
  of the last stage is as high as the timer goes. The gap above the stage
  before it is a grace period once the firing stops.
- The first shot after a rest is always from the first stage.
- When the weapon of the stage cannot attack the target, the stage before it
  is used. An odd weapon never gives way to an even one.
- A stage without a `StageN` is never used.
- Ends can be out of order. With 400, 200 and 600 the timer leaves stage 1
  for stage 3 on the way up, and stage 3 for stage 1 on the way down. A tick
  exactly on 400 or 200 belongs to stage 2.

The pages do not say what a frame of firing is. OpenYR counts every tick on
which the vehicle has a target that the weapon of its stage can hit and that
is in range, including the ticks spent reloading. Counting only the ticks on
which a shot leaves cannot be right for the installed values. The timer would
rise by 1 and lose 50 on each of the 15 ticks between two shots, and never
leave stage 1. The `StageX` page also speaks of a number of frames that
elapse.

So `YTNK` uses stage 1 for its first 200 ticks on a target, stage 2 from
tick 201 and stage 3 from tick 401. The reload in progress finishes first, so
the first shot of stage 2 leaves on tick 209. An elite changes over at ticks
101 and 201. From a full timer the usual tank is back in stage 2 after 4 ticks
without a target, in stage 1 after 8 and at rest after 12. An elite takes 2, 4
and 6.

The cannon follows the same ticks. Its ground weapons reload every 16
ticks at every stage, so its stage shots leave on the same ticks as the
tank's. Its air weapons reload in 16, 8 and 4 ticks, and the first shot of
each stage still waits for the reload in progress. The installed file
gives the cannon elite weapons and elite stage ends, and it never uses
them. The installed `YAGGUN` has no `Trainable` key, and a building
without one never gains a rank in OpenYR, which follows the ModEnc
Trainable page in reading the key that way. A structure with
`Trainable=yes` can collect the value of what it destroys and show a
rank, but no structure is given elite weapons, so a gattling structure
always fires the ordinary weapons at the ordinary stage ends.

None of this has been compared with the original game. These are the choices
OpenYR makes where the pages and the installed files do not decide.

- The page has the stage change both on reaching an end and on passing it.
  OpenYR changes it on the tick the timer reaches the end, in both
  directions.
- A new target in range keeps the timer rising, on the ground or in the air.
  So does the next target after a kill, which is found before the timer is
  looked at again.
- Driving after a target that is out of range counts as not firing, and so
  does an order to move or stop. At 50 a tick a short chase costs a stage.
  A Force Shield on the target changes nothing, because the tank goes on
  firing at it.
- A change of stage never cuts a reload short. The next shot has the damage,
  warhead, range and reload of the new stage.
- A burst of travelling rounds finishes with the weapon that began it. The
  timer goes on and the stage follows after the last round. No installed
  gattling weapon has one.
- A promotion keeps the timer and the stage. The elite ends apply from that
  tick, so a tank at 350 is in stage 3 a tick later and one at 600 drops to
  300. The elite weapon applies at once.
- An elite end that is missing uses the usual one. An end below zero or above
  2147483647 counts as missing.
- A weapon cannot attack a target if it does not resolve, does no damage or
  has a projectile without the matching `AG` or `AA`. An armour that takes 0
  percent and a target out of range do not count. ModEnc disagrees with
  itself about the first. One page builds on it and the other says that it
  needs Phobos.
- Negative rates turn the timer round, as the page says. OpenYR never lets it
  leave the range from zero to the last stage, which the page says a negative
  `RateDown` can do. The page also has every unit open with stage 1. A
  vehicle that spun up while idle does not.
- No more than six stages are read, the limit ModEnc gives.
- `Gunner=yes` with `IsGattling=yes` leaves the choice to the passenger.
- A structure picks its weapon for the kind of target, so the cannon
  reaches 6 cells on the ground and 12 in the air. The attack order check
  uses the same choice, and the nearest target is picked with the distance
  each weapon allows. No range ring is drawn for a structure, so none
  changes.
- A powered structure without a working grid does not fire, and its timer
  falls at `RateDown` until power returns. Holding a stage the gun cannot
  use would leave it ready at full speed after a long blackout, and the
  tank already falls back whenever it has no target in range. The
  blackout after a Force Shield works the same way, because it cuts the
  owner's produced power to zero. The cover itself does not stop the
  gun, and a shielded target does not either.
- A cannon drops an order when the target dies or leaves the range, as
  every other defence does, and picks the nearest target instead. The
  timer rises while anything the gun can hit is in range, also during a
  reload, and falls otherwise.
- A structure's timer lives with its gun. Selling, destroying or
  capturing the structure takes the gun away, so the timer goes with it
  and the next owner starts from the first stage. A structure that has
  not been placed yet has no timer at all. None of this has been compared
  with the original game.

The report, muzzle flash and impact follow the weapon that fires. The
cannon reports are `GattlingGunAttackLoop1`, `2` and `3` by stage, on the
ground and in the air. OpenYR does not play `DownReport`, which is
commented out in the installed file, and does not turn the barrels. Both
the timer and the stages are saved and count towards the state hash. A
save from before this has neither, keeps every byte and hash, and
restarts with the first weapon only.

The computer picks targets with the same check for air, ground and range as
the tank itself. The installed stages of each kind share a range, so its
choices stay the same. Yuri can build the tank in new matches (#1814). In a
match saved before that, it only appears where a map places it or an add-on
offers it. A structure that can fire answers through the same defence
table as every other structure, cannon included.

## Infantry group moves (#1116)

In a private offline skirmish on level ground at speed 3, I selected
infantry by dragging a box and sent them to clear tiles. After each
move I compared the centres of the first green row on the selection
bars. The offsets below use the same 1x projection as the [starting
groups](skirmish-setup.md#infantry-groups-at-the-start).

| Selection | Observed stops |
| --- | --- |
| Starting trio | The upper two bars stayed 30 pixels apart. The middle bar was seven pixels lower on both moves. |
| Pair selected from four | The upper bar stayed 15 pixels to the right of the lower one. |
| Pair and trio | The two tiles began two steps apart. They finished one step apart on the outward and return orders. |
| Same five and a vehicle | The vehicle stopped one tile to screen left of the pair. The trio was a step down and right of the pair. The next move preserved all three groups. |
| Two widely separated pairs | The four stopped as a pair and two singles on three consecutive tiles. A repeated click in flight and two subsequent orders kept that distribution. |

For example, the trio's three bar centres moved from (611, 553),
(641, 553) and (626, 560) to (851, 613), (881, 613) and (866, 620).
The next order put them at (1031, 523), (1061, 523) and (1046, 530).
In the first mixed move the vehicle bar was centred at x=865, the pair
around x=926 and the trio around x=956. The three x coordinates shifted
by 120 pixels on the return move. The measurements identify positions,
not the identity of each walker or the internal placement rule.

OpenYR resolves ordinary player moves to the same tile centre on the same
tick as a group in matches with field timing. World and radar commands
keep the original click. Single moves, precise destinations, attack-move
and other owners keep their existing behaviour. No random draw or new
save field is needed. Each walker saves its final place and path.

On each axis the simulation keeps the more populated of two columns
at the destination. With more columns it uses the middle one. Outer
columns compress to one step on each side. Two equally populated
columns with a gap can use three columns at the destination. These
choices and ties within a column are estimates.

A vehicle takes a whole tile first. Infantry can use free places beside
stationary friendly walkers. Candidate tiles must connect to the goal
or its accessible bank by legal steps for that unit. The search uses
the player's view of buildings and units. It ignores other owners'
destinations. During movement the actual occupants and terrain still
apply. An arriving walker can wait for a friendly walker taking another
place on that tile, or briefly for traffic crossing it. Crowded corridors
and the exact tie order in larger groups still need comparison.

### Separate move orders (#1131)

In OpenYR, a group choosing stops looks at existing friendly routes.
A vehicle or a single walker heading for the centre needs the whole
tile. A walker heading for one of the three infantry places leaves the
other two available. The same rule applies outside a full office and
when people walk out of a building or transport. A new stop or move
order releases the old destination. Other sides' orders stay private.

A vehicle on its last step can wait for friendly walkers turning across
its destination. In a test with one opening, six people walked through
that tile to places on either side. Two stayed at the door. The vehicle
then parked on the original tile. The wait uses the existing limit of
512 ticks so an interrupted walk cannot hold up a vehicle indefinitely.

This priority is an OpenYR decision. The [office trials](#where-people-stand-after-an-exit-1120)
covered parked vehicles. They did not establish priority for a vehicle
still on the way.

## Type registration

- Technos come from `[InfantryTypes]`, `[VehicleTypes]`, `[AircraftTypes]` and
  `[BuildingTypes]`, in list order. The position is the engine's array index.
- A reused list index keeps its first position but takes the last value.
- An ID listed twice registers once. Retail lists `NAPSYA` twice, giving
  402 buildings from 403 entries.
- A listed type without a section exists with engine defaults. Retail has 6:
  `YDUM`, `APACHE`, `CASYDN01`, `CATIME`, `CALA02`, `CALOND02`.
- Weapons are registered from firing slots. `WeaponN` and `EliteWeaponN`
  use separate sparse tables with the same `WeaponCount` limit. OpenYR
  accepts slots 1 to 64 and stores them from zero. A missing ordinary
  slot stays empty even if the elite slot exists. The same separation
  applies to `OccupyWeapon` and `EliteOccupyWeapon`.
- The registry keeps the first spelling of each weapon ID, ignoring
  ASCII case. The rules inspector shows every slot that refers to it.
  Resolve `DeathWeapon` references afterwards so destruction-only weapons
  cannot change slot order or supply an owner for a spawned missile.
- **Warheads** come from `[Warheads]` plus any referenced by weapons. 5 retail
  warheads (`ApocAPE`, `GRIZAPE`, `RHINAPE`, `Shock`, `MagneShakeWH`) are only
  referenced. Projectiles exist when referenced.
- Art comes from the `artmd.ini` section named by `Image=` (default: the ID).
  `Voxel=yes` means `<image>.VXL`/`.HVA` plus `TUR`/`BARL` parts; otherwise
  `<image>.SHP`. Cameos come from `Cameo=`/`AltCameo=`.

## Values

- No floats: `Decimal` stores value x 10^6 exactly (`Range=1.4`,
  `Verses=75%`, `CellSpread=.3`). Conversions are explicit:
  `to_leptons()` (x256, truncating; the engine's rounding is unverified) and
  `mul_int()` for damage x verses.
- Decimal parsing accumulates signed millionths with checked arithmetic (#406).
  Up to six fractional digits are retained; additional digits are truncated.
  The raw value must fit i64 before optional percentage division by 100, which
  truncates toward zero. The exact endpoints are `9223372036854.775807` and
  `-9223372036854.775808`; the latter now parses without requiring a positive
  intermediate outside i64. Out-of-range optional values remain absent,
  shown as `(default)` by the rules CLI, rather than panicking or wrapping.
  Lepton conversion widens the intermediate product to i128; its divided
  result always fits i64. Ordinary values and save encoding are unchanged.
  Authored parser and CLI cases check signed overflow, endpoint printing,
  percentage behavior and normal neighbors without retail assets.
- Integer construction and integer multiplication have an explicit native
  saturation policy (#408). `from_int()` clamps unrepresentable millionths
  to i64::MIN/MAX, including const evaluation. `mul_int()` computes its complete
  product and division in i128, truncates toward zero, then clamps only a final
  result outside i64. Representable products no longer fail because their
  intermediate product exceeds i64; public signatures stay unchanged.
  This intentionally changes former debug panics/release wraps at extremes,
  not ordinary arithmetic. It is not an observed original-game policy.
  The production callers are `WeaponSpec::damage_against` and the rules CLI's
  damage table; `from_int()` has only test callers in this repository.
  Signed endpoint/overflow/truncation cases run in both profiles. An authored
  four-verse combat fixture compares complete saved bytes and continued
  events/hashes with baseline production code. Save encoding is unchanged;
  old saves with extreme arithmetic operands now use the documented policy.
- `Verses=` has 11 entries in armor order `none, flak, plate, light, medium,
  heavy, wood, steel, concrete, special_1, special_2` (ModEnc "Verses",
  "Armor"). All 100 retail `Verses` lines have 11. An unspecified `Verses` is
  treated as 100% (to verify).
- Keys not given in the INI stay `None`, shown as `(default)`. Engine defaults
  are filled in only where documented and verified.

`WeaponSpec::from_rules` rejects negative stored ranges and converted ranges
above the existing snapshot limit of 16,777,216 leptons (#417). It validates
the complete i64 lepton value before creating the i32-backed `Fix`; large
positive ranges can no longer wrap into zero or a negative weapon range.
Valid ranges still truncate toward zero at 256 leptons per cell, including
zero, sub-lepton fractions and the quantized upper boundary. Snapshot loading
uses the same range constant and retains its previous acceptance domain.

The public signed `combat::cells_to_leptons` helper keeps its signature but
saturates unrepresentable results at i32::MIN/MAX instead of wrapping. Weapon
resolution applies its smaller nonnegative domain before calling this helper.
This is an explicit native boundary policy, not original range calibration.
Ordinary weapon ranges and save encoding are unchanged; unsupported rules
weapons resolve to `None` through the existing caller policy. Authored cases
cover negative/large values, fractional boundaries and unchanged save rejection.

Reload conversion is checked before narrowing to u32 (#419). An absent, zero
or negative stored `ROF` retains the existing zero-reload policy; positive
values through 4,294,967,295 are preserved, and larger values resolve to `None`
rather than wrapping to a shorter reload. This is native representability,
not calibration of the original game's reload limits or defaults.

The resolved weapon also passes the existing snapshot weapon-field validator
(#420). Damage must fit the unchanged symmetric range +/-2,147,483,647, and
each of the eleven verse multipliers must fit +/-1,000,000,000 raw millionths.
Range and speed retain their existing bounds. Unsupported values resolve to
`None`; public signatures, supported defaults and snapshot acceptance remain
unchanged. The same validator is reused rather than duplicating these limits.
This validates individual weapon fields, not every later composed combat
calculation. Authored debug/release cases check both signs, all armor entries,
exact boundaries and save/load roundtrips; ordinary combat proof compares
complete snapshots and continued state with baseline production code.

## Retail known answers (tests in `crates/yr-rules/tests/retail.rs`)

- The installed rules resolve 65 infantry, 80 vehicles, 12 aircraft,
  402 buildings, 204 weapons, 116 warheads and 39 projectiles. Including
  destruction adds seven weapons and one projectile. Every referenced
  weapon section exists and every armour value parses.
- The installed `RULESMD.INI` has 30 numbered elite slots across `FV`
  (17), `SREF` (1), `YTNK` (6) and `YAGGUN` (6). Three infantry types
  (`E1`, `E2` and `INIT`) specify elite garrison weapons. Together these
  slots add eight weapon definitions and the `SuperCometP` projectile
  (#1438). Check with `mix-dump rules <gamedir> FV SREF YTNK YAGGUN E1 E2 INIT`.
  [Elite weapons](#elite-weapons) describes when they fire.
- `HTNK` (UI "Rhino Heavy Tank" from `RA2MD.CSF`): 400 HP, heavy armor,
  900 credits. `120mm`: damage 90, ROF 65, range 5.75 cells (1,472 leptons).
- `[General] AISafeDistance=20`, the gather ring for script action 53.
  Map `[General]` overrides replace it. Values outside 1 to 64 cells are
  stored and rejected at team setup, so they never size the ring search
  (`docs/formats/ai.md`).
- `[General] AITriggerSuccessWeightDelta=20`,
  `AITriggerFailureWeightDelta=-50` and
  `AITriggerTrackRecordCoefficient=1`. Allied Bombard starts at weight
  50, between 10 and 50. Action 49,0 is the success mark scored when
  that team dissolves. The skirmish session arms that team after the
  setup fingerprint (`docs/formats/ai.md`).
- `MirageWH` loads as its own warhead (wood 30%), and `LUNARWH` keeps its own
  `Verses`.

## Structures and placement (issue #46)

Keys read for buildings, with retail evidence from `rulesmd.ini`:

| Key | Meaning | Retail evidence |
|---|---|---|
| `Prerequisite=` | Type ids or generic tokens that must be owned | `GAREFN`: `POWER,GACNST`; `GAWEAP`: `PROC,GAPILE,GACNST` |
| `PrerequisitePower=` etc. in `[General]` | Buildings behind the tokens `POWER`, `FACTORY`, `BARRACKS`, `RADAR`, `TECH`, `PROC` (`PROC` also takes `PrerequisiteProcAlternate=`) | `PrerequisitePower=GAPOWR,NAPOWR,NANRCT,YAPOWR`; `PrerequisiteProcAlternate=SMIN` |
| `Adjacent=` | Most empty cells allowed between the new footprint and an owned base building | 2 on most structures, 4 on defences, 8 on walls, 12 on shipyards |
| `BaseNormal=` | `no` means the building does not extend the buildable area | defences (`GAPILL`, `ATESLA`, `NASAM`) and walls |
| `FreeUnit=` | Unit that rolls out once the building is placed | `GAREFN`: `CMIN`, `NAREFN`: `HARV` |
| `Refinery=` | Takes harvester deliveries | `GAREFN`, `NAREFN` |
| `ConstructionYard=`, `Factory=BuildingType` | Hosts the Structures and Defences queues | `GACNST` (also `TechLevel=-1`: deployed from an MCV, never built) |
| `DeploysInto=` | Building type created by a vehicle deployment | #693 authored fixtures map `AMCV` to `GACNST` and `SMCV` to `NACNST`. Retail `PCV` maps to `YACNST` (#741) |
| `UndeploysInto=` | Vehicle type created when that structure packs up | Retail `YAREFN` maps to `SMIN`. `YACNST`, `GACNST` and `NACNST` map to `PCV`, `AMCV` and `SMCV` |
| `Wall=`, `WaterBound=` | Walls (overlay-like) and shipyards | `GAWALL`, `GAYARD` |
| `RequiredHouses=`, `ForbiddenHouses=` | Country gates | `AMRADR` Americans only, `GAAIRC` not Americans, `SNIPE` British only |

YR does not gate sides through `Owner=`: every retail structure lists all
ten playable countries there (`GAPOWR` includes `Russians` and
`YuriCountry`). The side gate is the construction yard in `Prerequisite=`
(`GAPOWR` needs `GACNST`, `NAPOWR` needs `NACNST`). The sidebar therefore
offers the structures whose `Prerequisite=` names the player's yard, with
`TechLevel=` from 1 to the skirmish level (10), filtered by the player's
country. `[Countries]` lists `0=Americans` first ("dialog returns 0 for the
first listing"), so the sandbox player is American. The yard is left out,
and older match lists keep walls and shipyards out. On EB1 without the newer
entries that gives 16 Allied structures after the unit slots.

Player production accepts a live owned unit named by
`PrerequisiteProcAlternate=` for the `PROC` token (#738). A mobile `SMIN`
can therefore satisfy that prerequisite. Enemy, neutral and destroyed units
give no access. The building path still uses the existing groups. Loaded
sessions reconstruct the alternate from the rules and the current units.
Computer production resolves the same mobile choices when starting a new
match (#739). The choice applies only to the corresponding `PROC` group.
Other prerequisites and the required factory still apply. The simulation
snapshot keeps the resolved AI gate so it resumes with the same behaviour
(`docs/formats/save.md`).

Placement rules in the sim (`Sim::can_place`), shared by the window ghost
and the `PlaceProduced` command:

- every footprint cell is on the grid, has no ramp and sits at one height
  level;
- every cell is land a tracked unit could enter (no water, cliff, wall or
  building) with no overlay (ore, gems, debris) and no ground unit on it;
- some footprint cell comes within `Adjacent=` empty cells (Chebyshev) of a
  building the same owner has with `BaseNormal=` not `no`. `Adjacent=0`
  therefore means touching, the ModEnc reading; the exact radius and the
  ore and slope rules are not yet verified against the Wine oracle.

The OpenYR Deploy key (`D`) supports each side's construction vehicle to yard
pair and any deployable refinery vehicle (`SMIN` to `YAREFN`). The vehicle must
be owned by the player and resolve `DeploysInto=` to a defined target building
with an art foundation matching `Role::ConstructionYard` (`Factory=BuildingType`)
or `Role::Refinery` (`Refinery=yes` or `ResourceDestination=yes`). The structure
footprint is centered on the vehicle's current cell using integer half-width and
half-height. Deployment shares the normal ground checks, exempts the deploying
vehicle from occupancy and needs no nearby base. The simulation checks the
footprint again when the order executes. A successful order replaces the vehicle
with one owned structure, preserving its health fraction and `BaseNormal=`
policy, and emits `Event::Placed` with the vehicle's `DeploySound=`
(`SlaveMinerDeploy`, sample `vsladepa`, for retail `SMIN`). A blocked order
leaves the vehicle available to move and retry. Authored Allied, Soviet and Yuri
scenarios verify these rules. Retail `PCV` deploys into `YACNST` on its 4x4
foundation (#741), and retail `SMIN` deploys into `YAREFN` on its 2x2
foundation with `BaseNormal=no` while keeping `PROC` access open (#746).
The same Deploy key packs a player-owned yard or deployed refinery back
into its vehicle when `UndeploysInto=` names that vehicle. A yard also
requires [MCV Repacks](skirmish-setup.md#moving-a-yard-1020). Packing
reverses the deployment offset on both axes. For a side of length `n`
the yard uses `(n - 1) / 2` and the refinery uses `n / 2`, rounded down.
The vehicle keeps the structure's health fraction with the same integer
ratio and plays the structure's `DeploySound=` (`SlaveMinerUndeploy`,
sample `vslade2a`, for retail `YAREFN`). A ground unit already on that
cell, or a structure that is not a yard or refinery, leaves the building
in place. A repeated order consumes it once. Retail `YAREFN` packs into
`SMIN` and can deploy again, and the mobile miner still satisfies `PROC`.

Retail `YAREFN` and `SMIN` both name `Enslaves=SLAV`, `SlavesNumber=5`,
`SlaveReloadRate=25` and `SlaveRegenRate=500`. `SLAV` is `Slaved=yes`
with `Storage=4` and `HarvestRate=150`. A placed or deployed structure
with those keys keeps up to five slaves. The first leaves on the placement
tick and the rest follow one reload interval apart. Each slave carries
four bails, spends the harvest interval on each one, and unloads at that
structure's exterior ring rather than at another refinery. A lost slave
waits the regen interval before it can be released again. Removing the
structure, including packing it back into `SMIN`, dismisses its slaves
without a death and drops any ore they were carrying. The mobile miner
does not release slaves while it is still a vehicle. These intervals are
the rules integers counted in sim ticks. The original frame clock and
the slave dock cell are still open. Mind control cannot take a slave or
its refinery.

A building with `BuildCat=Combat` uses the Defences queue. Other buildable
structures use the Structures queue. Each accepts one order at a time
and waits for placement after completion. Both draw gradual payments
from the same balance and use the owner's low-power factor and `BuildSpeed`.
Cancelling refunds the amount paid, including the full `Cost=` at Ready.
See [the independent queue observations](sidebar.md#independent-yard-queues-1016).

Completion plays `EVA_ConstructionComplete`. Placement uses the sound named
by `[AudioVisual] BuildingSlam=` (`PlaceBuilding`, sample `uplace`).

The native UI now acknowledges queued placement requests with text and a
footprint-center marker. Invalid locations show an unavailable message while
retaining the READY item and placement mode. These are presentation-only
policies (`docs/order-feedback.md`); footprint, adjacency, payment, command
ordering and save rules above are unchanged. A notice does not promise that a
later simulation tick can still accept the requested location. Original
acknowledgement appearance/timing remains uncalibrated under #97.

## Infantry and building entry

Select infantry and click a visible neutral or friendly building. A
civilian office fills in arrival order. Everyone eligible with a route
can start while a place is open. A repeat click keeps the routes of
people already walking there (#1064). The map owner stays the same.

For #1124 I placed two neutral offices with two places each in a private
offline match. Eight infantry approached the open office. Two entered
and six stayed selected on the ground beside it. I sent those six to
the second office through a single gap and clicked again during the
walk. Two entered and four stayed selected outside.

I emptied the first office and sent one person back in. Four more set
off from the second office. I then sent a person standing beside the
first office. That person took the last place. All four earlier walkers
finished the trip and stopped outside.

In two more trials a ground vehicle travelled with four infantry (#1125).
At both offices the vehicle and the two remaining walkers stayed
selected outside. See [building cursors](cursors.md#observed-building-actions-957)
for the mixed selection.

In OpenYR, field timing and infantry routes enable this behaviour.
Walkers who miss the last place use the nearest available infantry
positions along their existing routes, starting at the entrance.
Their orders become ordinary walks. A new vacancy needs a new click.
Accompanying ground vehicles stop within two cells of the foundation,
leaving the last two steps of the infantry paths clear. The specific
positions and the unit ID tie break for simultaneous arrivals are
estimates. Bunkers and older matches still reserve places on order.

If two people from the same side approach the same door, the second
waits for the first to enter (#1065). Reaching the cell centre clears
the first walker's movement target. Admission frees the cell later in
that tick. Stop cancels the reservation and a rival never joins the queue.

The OpenYR test on The Alamo leaves a person beside the entrance at
(70, 36) and sends two walkers through that cell. With a fourfold speed
difference, the second catches up and waits. A save on tick 14 replays
to one occupant on tick 18 and two on tick 22. These are controlled
test speeds. Offline group timing remains open under #963.

With no units selected, click the building once to inspect it. A selected
unit can also inspect a full friendly site. Where the player has control,
a second click on the folding arrows or D orders [evacuation](#voluntary-evacuation).
Ordinary selection respects `Selectable=no`. Occupied sites stay inspectable.

The installed infantry use `OccupyPip=PersonBlue` (E1), `PersonRed` (E2)
and `PersonPurple` (INIT). See [building status](shp.md#building-status-957)
for the visible indicators and [cursors](cursors.md#observed-building-actions-957)
for the skirmish observations.

The installed `RULESMD.INI` has three infantry with `Occupier=yes` (E1, E2
and INIT). GGI explicitly opts out. 164 building types have `CanBeOccupied`
and a positive `MaxNumberOccupants`, ranging from one to ten. The Alamo
(`XMP29U2.MAP`) places 38 eligible buildings. Match setup uses the merged
rules for each kind. A missing, malformed, zero or out-of-range capacity
disables entry. The simulation accepts counts from 1 to 255.

The retail test in `crates/yr-app/tests/retail.rs` counts registered types
by field. Counts describe this install. Several flags can apply to one type.

| Related order | Evidence in the installed rules | What OpenYR handles |
| --- | --- | --- |
| Capture and repair | 3 engineers, 38 capturable buildings, 8 with `NeedsEngineer` | [Engineer orders](#engineer-orders) use different targets from sidebar repair. Bridge huts remain open. |
| Infiltration | 1 infiltrator, 27 buildings with `Spyable` | Separate order still needed. |
| Boarding | 11 vehicle types with positive `Passengers` | [Ground transports](#ground-transports) can take foot passengers. |
| Deployment | 5 infantry and 1 vehicle with `Deployer`, 4 vehicles with `DeploysInto` | MCVs and the mobile refinery can convert to buildings. Two infantry types use [stationary weapons](#infantry-firing-positions). Area powers remain open. |
| Special structures | 1 each with `InfantryAbsorb`, `Bunker` or `Grinding`, 7 with `UnitRepair` | None of those fields grants ordinary entry. |
| Harvesting | 3 vehicles with `ResourceGatherer` | Ore unloading and refinery work use the existing harvesting orders. |

Run `cargo test -p yr-app --test retail retail_garrison -- --nocapture`
with `OPENYR_GAMEDIR` pointing at the installation to repeat the inventory.
The native entry and exit checks use the same session and order resolver as
the window.

## Infantry firing positions

In two offline skirmishes at 1512 by 982, a second click on a selected GI
raised a sandbag wall. D deployed a Guardian GI, who then fired a missile
without moving. The first packed up with D and the second with a click.
The selection stayed on the soldier. Comparing the opaque cursor pixels
with the installed sheet gave these matches.

| Pointer target | GI | Guardian GI |
| --- | --- | --- |
| Selected soldier | 110 before setup, 113 after | 112 after setup |
| Clear ground while deployed | 41 | 41 |
| Empty office while deployed | 41 | Unchecked |
| Clear ground after packing | 38 | 31 |

Frame 41 blocks movement. Clicking the office also left the GI in place.
The two samples after packing belong to the moving cursor sequence.

In the installed rules five infantry types set both `Deployer` and
`DeployFire`. Only two have directional `Deployed` and `DeployedFire`
sequences. Both use the M60 on foot (4 cells, 15 damage, 20 ticks).

| Type | Secondary | Range in cells | Base damage | Ticks between shots | Report |
| --- | --- | ---: | ---: | ---: | --- |
| E1 | Para | 5 | 25 | 15 | GIAttackDeployed |
| GGI | MissileLauncher | 8 | 40 | 40 | GuardianGIDeployedAttack |

OpenYR plays the configured `DeploySound` or `UndeploySound` once per
accepted change. It keeps the primary weapon and cooldown on the unit.
While stationary the soldier drops a target that moves beyond reach.
Movement, boarding and building entry resume after packing. A mixed order
still reaches other walkers.

The installed art gives both troops 15 setup frames and two packing
frames. The sequence delay table described in [SHP](shp.md) gives one
tick per frame for Deploy, DeployedFire and Undeploy. OpenYR admits a
shot on the first deployed tick. The precise first shot time and target
selection against other armour types still need independent measurements.
The retail animation test checks the two bodies, shadows and six firing
frames in all eight directions. The match test on The Alamo uses a
stationary target at maximum range and saves during both transitions.

## Ground transports

The installed rules give the two trainable ground carriers different
capacities. These are the values for this installation.

| Type | Passengers | SizeLimit | EnterTransportSound | LeaveTransportSound |
| --- | ---: | ---: | --- | --- |
| FV | 1 | 1 | IFVTransform | IFVTransform |
| HTK | 5 | 2 | EnterTransport | ExitTransport |

OpenYR counts each infantry unit's `Size` against the total and
`SizeLimit` against the individual. Both E1 and E2 use one place.
All three fields must be integers from 1 to 255. Naval, flying, harvesting
and deployable vehicles use other orders. The check for ground travel
accepts normal and CrusherAll movement zones, or an omitted zone.

Select infantry and click a friendly carrier. The cursor shows whether
any selected unit can reach it and fit. Shift keeps selection available.
Each eligible walker can head for a physically empty place, even when
another walker has a reservation. Walkers follow a moving vehicle.
Only a reserved walker who reaches an adjacent cell with a legal step
can leave the map and fill the indicator. Select the vehicle and click it
again or press D to unload. Passengers leave in
[reverse boarding order](#passenger-order-and-direction).
If every neighbouring cell is blocked they wait inside for another order.

In a private offline skirmish a second click emptied the selected FV.
In a separate run, pressing D with five passengers aboard the HTK gave
successive counts of 5, 4, 3, 3, 2, 1, 1, 1, 1 and 0. The first passengers
were already walking outside while later ones were still aboard. The
samples cover uneven intervals and cannot establish a tick rate.

OpenYR waits for each passenger to reach its first reserved cell before
releasing the next (#1103). Each walk starts at the vehicle's position
and uses the passenger's speed on the exit terrain. Each release clears
a place and triggers the configured sound. Repeating D cannot speed this
up. Moving the carrier cancels the remaining releases. Stop between
exits keeps the unload running. A walker already outside finishes the
first step.

The FV changes [appearance](vxl.md#passenger-appearance-1104) while
occupied. Its passenger can also change its [weapon or repair ability](#passenger-weapons-and-vehicle-repair).
Run
`cargo test --release -p yr-app --bin openyr -- boarding --nocapture`
with `OPENYR_GAMEDIR` set to check both carriers, sound cues, input and
[save handling](save.md#ground-transports).

### Passenger survival (#1233)

In two offline skirmish trials on level ground, five numbered conscripts
boarded a stationary HTK. Two other infantry destroyed it with rifle fire.
Recalling the team showed all five with full health bars next to the wreck.
They followed a move order and boarded a second HTK. All five returned
again when it was destroyed. Their positions around the wreck varied.

A single GI also returned after each of three FV losses. In the injury
trial the same numbered soldier had 10 green pixels out of 16 both before
boarding and after the loss. This measures the displayed bar, which
cannot resolve every hit point. Neither vehicle section in the installed
rules specifies a passenger survival rate. These trials give no basis
for applying a crew escape roll to seated infantry.

OpenYR puts the passengers back on the field in the destruction tick
with their existing IDs and health. It tries separate neighbouring cells
first, then uses free infantry places on shared ground. A passenger with
no legal place dies. A soldier still approaching stops. The exact timing,
scatter order, blocked exits and interrupted approaches are simulation
choices pending separate observations. These trials did not test other
damage types or open-topped vehicles.

### The last transport seat (#1137)

In one private offline skirmish I assigned two engineers to 1 and 2.
They approached a one-seat vehicle from different distances. The vehicle
was on the right of the screen. I checked who remained selected and
recalled both numbers separately before unloading.

| Order | What happened |
| --- | --- |
| 1, Shift+2, click | Both walked. The nearer person, 2, boarded. The other stopped short and stayed selected. |
| 2, Shift+1, click | Both walked. The nearer person reached the vehicle and waited. The farther person, 1, boarded. |
| Send 1 first, then send 2 separately | The vehicle still offered entry to 2. The nearer person waited for 1 and stayed outside. |
| 2, Shift+1, click, then 1 and Stop | The waiting person, 2, boarded without another order. |

The full vehicle showed the barred cursor. Clicking it left the person
outside selected. The runs used the same two people and different
starting positions. They do not establish priority for a box selection
or the order of several waiting people.

OpenYR gives the most recent Shift+number additions first choice on a
boarding click. Within each set it keeps unit ID order. A separate
later order keeps an earlier reservation intact. An eligible walker
without a place can follow the carrier and wait nearby. A cancellation
offers the place to waiting walkers in unit ID order. Once the seats
actually fill, any walker who no longer fits stops. The entry sound
and filled indicator both follow admission. See the
[save checks](save.md#ground-transports).

Two walkers can aim for the same cell. If the waiting walker gets
there first, OpenYR looks for another open cell beside the carrier
for the walker with the reservation (#1599). If none is reachable,
the reservation stands. The walker retries at the usual blocked route
interval. The trials above establish who boards first. The path and
retry interval are simulation choices.

Before searching for a route, OpenYR checks the cells beside the
carrier (#1602). It skips the search if no free cell allows a legal
last step, including the usual corner and height checks.
The preview uses the same visible obstacles as the route search.
A walker already in position can still board. A walker with a
reservation checks the approaches again on each retry.

### Exit direction

In a private offline match at speed 1, a single passenger boarded an
HTK, rode to a clear patch of level ground and got out. I repeated this
at each of the eight screen headings, waiting for the vehicle to stop.
D and a second click on the carrier both released the passenger behind
the original heading (#1113).

For example, a leftward approach left the passenger on the right. After
a rightward approach the passenger stood on the left. Yellow pixels on
the passenger were 132 and 139 pixels from the centre of the carrier bar
along the horizontal axis. Two diagonal map steps project to 120 pixels
on that axis. Across the other axis, up and down gave about 60 pixels of
separation after allowing for the bar height. These are consistent with
a two-cell walk plus a small offset within the cell. They do not identify
the exact foot position.

The up-right approach (cell -y) gave a different vehicle pose. With both
a click and D, the vehicle began turning towards screen right before its
red passenger indicator disappeared. The walker moved down and left while
the turn finished. An earlier FV capture shows the same change of pose.
The other seven stopped approaches kept their heading. In a separate trial
D stopped a moving vehicle short of the requested destination.

OpenYR starts a clockwise eighth turn at heading zero. It uses the driving
turn rate and releases at the midpoint, an estimate since screenshot
writes stall play. A passenger leaving during the turn uses the
original rear. Once the turn finishes, the next passenger uses the
new heading (#1203). On clear ground the first step reserves a cell
behind the vehicle. A second step in the same direction is an ordinary
movement order that can be replaced or stopped. Both steps check
terrain and diagonal corners.

### Passenger order and direction

In a private offline match at speed 3 I gave each of three infantry a
number key. I recalled them one at a time and checked the occupied
places after each arrival. The map set `[Unload] Rate=.090` to leave
time to select each walker after pressing D. The numbers beside their
health bars identified the passengers (#1151).

| Boarded | First out | Second | Last |
| --- | --- | --- | --- |
| 1, 2, 3 | 3 | 2 | 1 |
| 3, 1, 2 | 2 | 1 | 3 |

The carrier started facing up and right with its selection bar at
(822, 462). It turned right during the first exit. Reading the centres
of the first green row, number 3 stopped at (763, 500), down and left.
Numbers 2 and 1 stopped at (703, 470) and (688, 463), directly to the
left. I boarded the same three again without moving the carrier. This
time it kept facing right. All three stopped to the left at (718, 463),
(703, 470) and (688, 463) in exit order.

A separate five-person unload gave the same split. Relative to the
carrier bar at (921, 422), one walker stopped down and left at (862, 460).
Three stopped to the left at (787, 423), (817, 423) and (802, 430).
The fifth place was up and left at (862, 400). These groups identify
the landing tiles. The order of places within a tile remains open.

### Landing groups

I unloaded five infantry from a stationary carrier facing screen right at
speed 1. I repeated the run after parking another vehicle on the usual
landing tile, then again with the vehicle one step closer. The same five
infantry boarded between trials. Coordinates below are centres of the
first green row of each selection bar in the private captures. The
carrier bar stayed at (1083, 372).

| Ground behind carrier | Upper pair of the trio | Lower member | Other two |
| --- | --- | --- | --- |
| Clear | (949, 373), (979, 373) | (964, 380) | (1009, 343), (1039, 343) |
| Second step occupied | (1009, 343), (1039, 343) | (1024, 350) | (1084, 320), (1099, 313) |
| First step occupied | (1009, 343), (1039, 343) | (1024, 350) | (1084, 320), (1099, 313) |

I checked the boots in the preceding unselected frames. In a 14-pixel
strip around each bar centre, the lowest dark, non-black boot pixels were
27 pixels below the bar in 14 of the 15 samples and 28 in one. The black
shadow extended farther. Changing pose shifted the boot centres sideways
by up to five pixels. The bar spacing matches the [starting
positions](skirmish-setup.md#infantry-groups-at-the-start). A separate
move order to clear ground produced the same trio and a pair one tile
away (#1116).

In a current match each landing tile takes up to three infantry. The
simulation tries the upper two places first, then the lower one. A
different pair appeared in the blocked runs. The choice of places within
a pair remains approximate. Full or blocked paths advance clockwise to
the next two-step route. If none fits, one clear first step suffices.
Blocking every first step keeps the remaining passengers aboard (#1114).

Only stationary friendly infantry at distinct known positions can share
a final tile. The first step, ordinary routes through the tile, other
owners and vehicles keep whole-cell occupancy. On a diagonal approach,
walking directly to an offset can cross a parked vehicle in a side tile.
Walkers now cross the common corner before heading to their place (#1117).
The tests cover both sides of all four diagonals on clear and rough
ground and a save just after crossing.

A vehicle or a lone walker can also step into an occupied side cell after
a turn (#1592). Even a centred route can land on the two grid lines at
once. For example, a step from (3.5, 5.5) to (4, 5) puts the unit in
(4, 5) before it enters (4, 4). Field movement checks the cell at the end
of the stride. If another ground unit holds that side cell, the mover
spends the stride towards the first point inside the diagonal tile. The
route still leads to the original waypoint. This applies the engine's
occupancy rule. The precise path around another unit remains unmeasured.

### Passenger exit timing

The earlier estimate of 19 ticks came from screenshot file times at
speed 1 (#1114). Four gaps took 7.78 to 8.01 seconds with captures in
the middle. I repeated the offline test with no screenshots between
exits. I used the boarding and exit sounds and checked the carrier
and walkers in the final frame. I timed playback starts in the Wine
DirectSound trace, separating the exit effect from other sounds by
duration and volume (#1148).

The table shows milliseconds between starts, then the total from
first to last. All runs used a stationary five-seat carrier and the
same infantry type. The speed column is the number in the lobby.

| Speed | Exit sound | Rate | Four gaps (ms) | Total (ms) |
| --- | --- | --- | --- | --- |
| 1 | Standard | .016 | 1125, 1278, 1133, 1268 | 4804 |
| 1 | Standard | .016 | 1282, 1278, 1280, 1201 | 5041 |
| 3 | Standard | .016 | 670, 669, 769, 672 | 2780 |
| 3 | Standard | .016 | 767, 671, 769, 767 | 2974 |
| 5 | Short marker | .016 | 243, 269, 238, 225 | 975 |
| 5 | Short marker, extra walkers nearby | .016 | 478, 374, 317, 217 | 1386 |
| 5 | Short marker | .050 | 834, 749, 752, 929 | 3264 |
| 5 | Short marker | .050 | 719, 882, 703, 752 | 3056 |

At speed 5 the standard effect started four times in each of two
runs. The sample lasts 465 ms and the event allows two simultaneous
copies. Overlap could hide a start. I changed only the carrier's
`LeaveTransportSound` to `GenericBeep` for the marker runs, then added
a map override for `[Unload] Rate` in the last two runs (#1149).
Those longer gaps show the rate affects unloading.

The regular gaps at speeds 1 and 3 fit about 14 to 16 steps of 80 and
48 ms respectively. These step lengths also fit the opening credit
sound timestamps. At speed 5 the first marker run fits about 15 steps
of 16 ms per passenger. These are estimates. Playback scheduling,
other walkers and machine load can change the observed intervals.
The measurements do not establish exact rounding or random variation.

OpenYR converts the merged rate from game minutes at 900 ticks per
minute and rounds up. The installed `.016` gives 15 ticks and `.050`
gives 45. Missing, non-positive, malformed or unrepresentable values
fall back to 15. The chosen game speed controls the clock. The
simulation waits longer if the previous passenger is still stepping
out. See [transport saves](save.md#ground-transports) for older waits.

In two offline trials with three passengers aboard, Stop between the
first and second exits left the unload running (#1152). The second
trial reselected the carrier before Stop. The three exit sounds began
at offsets of 0, 4336 and 8531 ms. OpenYR keeps the turn and countdown
active through Stop. I only tested Stop after the first exit in the
original game.

In a separate trial I boarded 1, 2 and 3 and gave a movement order
after 3 left. The vehicle drove four tiles to the right with two
places occupied. Number 3 stayed behind. A second click at the new
stop released 2, then 1.

## Competing orders

In two offline skirmishes, computer infantry entered an empty office
(`CATEXS07`) near their start. The trim changed to their colour. A GI
saw entry chevrons before occupation and an attack cursor afterwards.
With no unit selected, clicking the occupied office showed selection
corners and filled places. D and a second click left those places filled.
The comparison used a private map with closer starts and longer sight.
The second run raised health to keep the observers alive.

A neutral map bunker (`NABNKR`) showed different cursors in two early
runs. Later tests moved nearby vehicles away and changed capacity on
the map (#1089). With one place filled out of two, a second GI saw
entry chevrons and walked in. A third saw a target over the roof and
lower wall. A click sent that unit towards the site and the health bar
shortened. Inspection showed a plain pointer. Neither a second click
nor D emptied the bunker. A one-place bunker also showed a target
when full.

In another match the computer filled three of eight places before any
local order. Three local infantry received entry orders in succession.
The indicator grew from three to four, then six. D left all six inside.
The occupied exterior kept its neutral trim. Capacity, starting positions,
sight and strength were adjusted for these comparisons. The captures
stay private.

OpenYR resolves competition as follows. These are implementation choices.
The recordings do not establish the tie break or computer decision rate.

- The first arrival controls a civilian site and other sides stop
  their approaches. Friendly walkers finish outside when the site fills
  [during the walk](#infantry-and-building-entry).
  A player-built bunker admits its owner only.
- A neutral bunker stays neutral. Occupants share its capacity. Each side
  inside sees the foundation. After arrivals, walkers keep reservations
  in unit ID order while places remain. Unit ID also breaks same-tick ties.
- Once every 30 ticks a computer with a base can send one idle guard
  to a reachable site whose centre is in sight. Scouts and attack teams
  keep their assignments. Nearby opponents can acquire a visible hostile
  site, then release it when the last occupant leaves a neutral building.
- Only a locally controlled site accepts an evacuation order. Sale and repair
  still check property ownership. The map, pointer and radar follow the
  session's fog setting. A reservation never changes the exterior.

The `retail_garrison_computer` test stages two observers and an idle
opponent near the office at (70, 37) on The Alamo. The computer issues
the entry order. With seed 42 the office changed hands on tick 55.
Run `cargo test --release --workspace garrison` to include competing
orders, forced exits, fog, radar and save restoration.

### Passenger weapons and vehicle repair

In two offline skirmishes on a private test map, a single-seat carrier
changed its launcher when a GI boarded. The loaded vehicle fired short
ground bursts. Unloading restored the launcher. In the second trial an
engineer boarded another carrier. A click on a smoking friendly vehicle
sent the carrier across the field. The smoke cleared and the repair
cursor changed once the target was healthy (#1216, #1217).

The installed rules define 17 numbered weapons on the gunner carrier.
The passenger's zero-based `IFVMode` selects `Weapon1` plus that offset.
The turret index only selects artwork. These values come from the rules.
The skirmishes did not measure shot intervals.

| Passenger | Mode | Weapon | Damage | Reload ticks | Range in leptons |
|---|---:|---|---:|---:|---:|
| Empty | 0 | HoverMissile | 25 | 50 | 1536 |
| Engineer | 1 | RepairBullet | -50 | 80 | 460 |
| GI | 2 | CRM60 | 25 | 15 | 1536 |
| Guardian GI | 16 | CRMissileLauncher | 30 | 40 | 2048 |

OpenYR keeps the ordinary weapon until admission and uses it again
after release. A missing numbered entry leaves a gap. An unresolved
mode falls back to the ordinary weapon. Existing cooldowns continue
when the passenger changes. Each shot keeps its launch mode for sound
and muzzle effects, including when a match resumes during an effect.

The repair tool applies its armour multiplier to damaged ground vehicles
owned by the player. It cannot acquire enemies or target the carrier
itself. Health stops at the vehicle maximum. The observed order was
manual. Automatic repair, allied targets, exact burst timing and special
warhead effects still need separate trials (#955).

## Engineer orders

Two offline matches on The Alamo tested a single engineer per order.
Map overrides placed structures near the start, adjusted the starting
units, sight, strength and costs, and made both sides American. These
observations establish the result of a single entry.

| Target | Before entry | After entry |
| --- | --- | --- |
| Neutral power plant at 96/256 health | Gold chevrons | Yellow trim, same damage and a power reading |
| Same plant, now owned | Green wrench | Full health, 200 power, no credit charge |
| Intact owned plant | Slashed wrench | No entry |
| Neutral civilian office at 48/256 | Green wrench | Intact exterior, still neutral |
| Rival barracks at full health | Gold chevrons | Yellow trim and access to infantry production |

In each successful case the engineer disappeared. The office permits
occupation and disables `ClickRepairable`. That switch governs sidebar
repair. An engineer can restore a repairable friendly building or a
neutral civilian host with no opposing occupants.

The neutral oil derrick paid 1,000 on capture. Taking it from a rival
skipped the initial payment. Both continued in steps of 50. This map
overrides the base amount of 20. OpenYR reads `ProduceCashStartup`,
`ProduceCashAmount` and `ProduceCashDelay` from the merged rules. It
counts 100 ticks from capture for this map and stops paying on sale or
destruction. No timer precision is inferred from the credit display.

### Group engineer orders (#1253)

In two more private skirmishes on The Alamo I slowed Allied engineers
to `Speed=2` to separate their arrivals. I used the select-by-type
shortcut and gave each group one order. The counts below exclude
selection replies. Each click produced one order reply.

| Target | Sent | Still selected | Sounds after the reply |
| --- | ---: | ---: | --- |
| Intact neutral power plant | 4 | 3 | Capture announcement |
| Neutral power plant at 160/256 | 3 | 1 | Capture announcement, then repair effect |
| Owned power plant at 160/256 | 3 | 2 | Repair effect |
| Neutral office at 48/256 | 2 | 1 | Repair effect |

On the damaged neutral plant the capture announcement started 8.90 s
after the reply and the effect followed 1.50 s later. In an earlier
two-engineer trial they started together. On the owned plant the
distant engineer kept walking after the repair and stopped outside.
These timings distinguish events. They depend on the starting positions
and speed override.

OpenYR sends each reachable selected engineer. The simulation checks
sight, health, access and the original owner before applying arrivals.
The first arrival captures and preserves damage. At a repairable
damaged site the remaining orders become repairs, including any other
arrivals on that tick. Unit ID breaks ties. The repair restores full
health and ends any paid repair. Spare engineers finish walking and
stay selected. An unrelated change of owner cancels the job.

Computer orders, allied access, bridge huts and other special rewards
still need separate checks.

### Hospital and machine shop recovery (#1142)

In two private offline skirmishes I sent an engineer into a neutral
site and watched an injured unit away from the building. After taking
`CAMACH`, the vehicle went from 8 filled places out of 17 to 17.
After taking `CATHOSP`, the engineer still in the field went from 4 out
of 8 through 5 and 7 to 8. Both maps used 32-frame intervals to make
the change easy to see. The vehicle trial used 10 health per step and
the infantry trial used 20. The [symbols](shp.md#recovery-indicators-1143)
remained visible at full health.

The installed rules give `CAHOSP` and `CATHOSP` one level of
`InfantryGainSelfHeal` and `CAMACH` one level of `UnitsGainSelfHeal`.
These values come from the installed `[General]` section.

| Class | Interval | Health per level |
| --- | --- | --- |
| Infantry | `SelfHealInfantryFrames` = 50 | `SelfHealInfantryAmount` = 20 |
| Vehicles | `SelfHealUnitFrames` = 75 | `SelfHealUnitAmount` = 5 |

OpenYR checks the current owner of each live site on multiples of the
interval, before resolving engineer arrivals. It adds the levels for
each side and caps recovery at maximum health. A missing, nonpositive
or invalid setting disables that contribution. Only living units in
the field receive health. Neutral owners, aircraft and passengers are
outside this rule. The trials leave the precise phase, stacking and
those exclusions unconfirmed.

## Damage and garrisons

For #962 I ran offline skirmishes in a disposable installation. I placed
neutral offices (`CATEXS07`) and bunkers (`NABNKR`) with strength 256
and varied their starting health. I selected a GI and checked the cursor,
orders, people icons and exterior. Each pair below differs by one point.

| `[AudioVisual] ConditionRed` | Target cursor | Entry chevrons |
| --- | --- | --- |
| Installed `25%` | 64 | 65 |
| Map override `0.375` | 96 | 97 |

Both hosts refused entry at the boundary. After an engineer repaired the
two 96-point hosts, both offered entry again. OpenYR tests the current
health on every order. Missing or invalid thresholds use one quarter.
The native test uses the existing repair service to cross the boundary
one point at a time. An engineer restores the whole building on arrival.

- The empty office showed its damaged exterior at 64 but looked intact
  at 65 and 128. Its first occupant changed the exterior and trim.
  Entering the red band cleared both and returned the occupant to the map.
- The bunker already showed damage at 128. In a separate run I raised
  its strength to 1,024 and started it at 65/256 of that strength. The
  selected bunker kept its occupied exterior and one filled place after
  its bar turned red. A selected GI saw the target cursor.
- Three infantry already walking to the office finished the approach
  after its health fell into the red. They stayed outside.
- With barricades leaving a single opening, all three occupants emerged
  when the office took damage. With a vehicle on the only open cell,
  neither of two occupants returned. Moving the vehicle away and selecting
  infantry across the map found only the three who had stayed outside.

OpenYR uses the negative tech level of the 163 civilian hosts to
distinguish them from the one buildable bunker. A host without a tech
level defaults to civilian behaviour. Damage releases reservations but
leaves the route intact. OpenYR checks the offices still standing after
all impacts. In matches with field timing their occupants use the same
[walk from the opening](#where-people-stand-after-an-exit-1120) as a
voluntary exit. They appear together on the damage tick. Movement can
start on the next tick.

For #1122 I used two offices at 65/256 health with strength 1,024.
On clear ground three people appeared together below the damaged
office and walked apart. For the other office I left one opening at
(53,60) and parked vehicles on (54,59), (54,60) and (54,61).

Six places were filled and two infantry were outside. When the bar
turned red the trim changed, all six places cleared and I saw one
infantry bar in the opening. I moved the vehicles and sent the group
onto clear ground. Eight bars were visible with the office still
standing. I excluded two earlier counts because the office had already
collapsed. These observations establish the survivor count. The precise
tick of the first step remains an estimate.

The captures stay private. Run `cargo test --release --workspace garrison`
to check the boundary, repairs, exit paths, session restore and artwork.
Set `OPENYR_GAMEDIR` for the installed data checks.

### Lethal hits on an occupied office (#1237)

In two private offline trials I reduced the office's strength so a
single rifle hit destroyed it without an earlier red-health step.
I numbered the three occupants before entry. With open ground, all
three reappeared together beyond the bottom corner. With a vehicle
parked in the only opening, moving it after the collapse and recalling
the team returned nobody. Selecting the remaining infantry found five
of the original eight.

In current matches OpenYR finds a way out before clearing the civilian
foundation. It uses the same outward walk as a voluntary evacuation.
A sealed perimeter kills the trapped group. OpenYR preserves survivor
health and uses its existing tie breaks for available positions. Neither
detail was measured. The bunker trial did not isolate a single impact,
so bunker destruction, sale and older matches retain their previous
rules.

## Responses from occupied sites

I ran two offline matches on The Alamo with a single place in an office
(`CATEXS07`) and American infantry on both sides (#991). Map overrides
brought the starts closer, raised sight and health and limited the
damage and reach of units outside. The same infantry entered the office
with either value of `CanOccupyFire`. With `yes`, selecting the office
and pointing at the nearby enemy power plant showed a red target.
After the order, the plant took damage, started repairs and eventually
disappeared. With `no`, clicking inspected the plant. The office still
showed its occupied exterior.

In another run I increased the damage and reload interval for the
occupant to separate the window flashes. The computer took the office.
A flash appeared on its right side near passing opponents. The first
`MuzzleFlash0` pair in the building's art section places that flash
45 pixels right and 26 down from the projected foundation centre.
OpenYR uses the weapon's `OccupantAnim` with its own palette brightness
and honours explicit `Translucency` percentages. The comparison checks
the window position and a bright core. It does not establish an exact
blend equation.

`RULESMD.INI` selects `OccupyWeapon` per infantry type with `Primary`
as the fallback. The `CombatDamage` section supplies `OccupyWeaponRange`
(5 cells), `OccupyDamageMultiplier` and `OccupyROFMultiplier` (both 1.2).

### Occupied building reload (#1205)

In private offline matches on The Alamo at speed 3, I sent GIs into
the same office one at a time. I checked the occupancy marks and left
the building to respond to passing enemies without an attack order.
I used a short sound as the `UCPara` report and timed the starts of
that sound. Map overrides reduced damage, increased health and kept
targets in sight and range. Only the first row uses the installed
reload and rate together.

| ROF | OccupyROFMultiplier | One GI | Two GIs | Three GIs | Four GIs |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 15 | 1.2 | 13 or 15 | 5 or 7 | 5 | |
| 31 | 1.2 | 25 or 27 | 13 | 9 | 5 or 7 |
| 31 | 2.0 | 15 or 17 | | | |
| 24 | 1.2 | about 20 | about 10 | | |

These are common gaps in estimated ticks at about 48 ms per tick.
For example, with ROF 31 and two GIs, 20 consecutive intervals averaged
624 ms. With the installed settings and three GIs, 77 intervals averaged
240 ms. A higher rate shortened the delay. The trials do not establish
the exact rounding, the source of the variation or mixed-group timing.

OpenYR divides the weapon delay by the rate, rounding up to whole
ticks. Each armed occupant advances the shared clock once per tick.
Each shot starts a fresh interval. Three GIs therefore keep a five-tick
gap instead of periodically firing after four ticks. The building can
fire at most once per tick. The installed-data test
`retail_garrison_damage_and_reload_follow_each_occupant` checks damage
against the first armour class and the single-occupant delay. Only
the GI timing has an offline comparison.

| Infantry | Damage | OpenYR ticks between shots with one occupant |
| --- | ---: | ---: |
| GI | 36 | 13 |
| Conscript | 24 | 17 |
| Initiate | 75 | 13 |

OpenYR responds to the nearest visible hostile ground unit. Structures
require an explicit order. Distance from the footprint, ties by ID and
rotation in entry order are implementation choices. Allied access
remains open under #963.

## Voluntary evacuation

In private offline skirmishes I surrounded a neutral office and a
player-built bunker with barricades, leaving one cell open (#985). I
used map overrides to keep the hosts at full health and to make the
bunker available near the starting units. I discarded a run in which the
office took damage. I counted the filled places before ordering an exit
and selected infantry across the map afterwards. Where units overlapped,
moving the group onto open ground made the count clear.

| Opening | Occupants before the order | Places filled afterwards | Infantry recovered |
| --- | --- | --- | --- |
| Clear | 1, 2 or 3 | 0 | All |
| Vehicle on the last cell | 1, 2 or 3 | 0 | None |

The occupied exterior cleared in both cases. The order was available even
with the vehicle in place. Moving it away afterwards did not release any
more people. A second click and D gave the same result.

### Where people stand after an exit (#1120)

In a private offline skirmish at speed 3 I used two offices on level
ground. Both had eight places, increased sight nearby and protection
from damage. I counted the occupied indicators before evacuation. I
measured the first green row of the selection bars before issuing any
new move, then sent the group into the open to separate overlaps.

| Outside the office | Observations |
| --- | --- |
| Clear perimeter | Three people finished on the same side. Their bar centres were (978,317), (948,332) and (933,354). |
| Clear, eight people | Both the second click and D emptied the building. The first image after D showed people together below the front corner. They walked apart. Two trials gave different final positions, including a trio at (978,317), (1008,317) and (993,324). |
| Only one opening | Eight people left through it. Seven bars were distinguishable after the walk. All eight entered again. |
| Vehicle one step beyond that opening | Five bars were distinct. After I moved the vehicle and sent the group across the field, eight bars were visible. |
| Three vehicles across the far side of the opening | One bar was visible at (483,302). Clearing the vehicles and moving the group recovered all eight. |

In the last trial the vehicles left the doorway itself free. A vehicle
on the doorway in #985 prevented any survivors. Counting the bars at a
crowded exit alone cannot establish losses.

In matches with field timing, OpenYR uses the free perimeter cell closest
to the front corner (both map coordinates increasing). Walkers start
together there. They use the [infantry places](skirmish-setup.md#infantry-groups-at-the-start)
on neighbouring ground outside the perimeter, turning around a wall
where needed. Walkers turning a corner get time to pass before someone
stops there. A person without a reachable place waits at the opening.
A new order can interrupt the walk. The whole group is lost only if
there is no open perimeter cell.

The nearest opening, the order of people and the rotation of free
places with the tick are estimates. The observations do not determine
exact routes around a parked vehicle. Player-built bunkers use this
walk on a voluntary exit. Civilian buildings also use it when
[damage forces people out](#damage-and-garrisons). Building removal
and matches without field timing keep their immediate placement rules.

## Harvester docking

The retail `GAREFN` art foundation is 4x3. Testing adjacency to the
footprint centre leaves every accepted cell inside the blocked building,
so a full harvester never delivers (#68). The prototype accepts the
exterior one-cell ring around the chosen owned refinery's whole footprint.
The movement system approaches its centre and substitutes a standable
cell outside it. Legacy refinery unit markers use a 1x1 footprint.
This is a prototype docking policy; exact docking cells, queue reservations
and Chrono Miner teleportation still need Wine validation.

In new matches, a loaded ordinary harvester picks the live owned refinery
nearest to it by squared lepton distance to the footprint centre, with ties
going to the lower building ID (#1789). It makes that choice once when
turning for home and keeps it until unloading finishes, choosing again only
if that refinery is destroyed, sold or no longer owned, or if a river or
wall leaves no way to it. It then takes the nearest one with a route. Units
in the way do not count, so a busy refinery keeps the existing perimeter
queueing. With no way to any refinery, the harvester waits. Slave miners still return only to their own
structure, and older saves keep the first-built refinery choice. Picking
the nearest refinery first is an engine assumption and has not been
compared with the original game.

The harvester must remain beside a live owned refinery throughout its
30-tick unloading timer. Destroying the host preserves the cargo and
restarts the approach when a replacement refinery is available (#69).
No credits arrive at a destroyed or enemy refinery.
These checks and the saved integer timer are part of the simulation.
`Sim::refinery_unloading` reads elapsed ticks for presentation without
advancing state or changing its hash.

## Support buildings in new matches (#1847)

New matches give five standing buildings their rules effects. A match
restarted from an older save keeps them inert, because the save carries
no support table and the state hash and save bytes stay as they were.
The computer gets the same effects when it owns such a building.

An ore purifier (`OrePurifier=yes`, GAOREP in the installed rules) adds
`[General] PurifierBonus` to every ore delivery of its owner. The
installed value is .25, so a 400 credit load pays 500, truncating any
fraction. Every purifier a player owns adds its own share, so two pay
600 for that load, and none of them needs power although the type says
`Powered=true`. Both follow the ModEnc page on `OrePurifier`, which
gives the count times `PurifierBonus` and notes that power stopped
mattering with Yuri's Revenge. The installed `AIVirtualPurifiers=4,2,0`
counts purifiers the same way for computer players and is not read yet
(#1861). Slave miners and Chrono Miners deliver through the same
unloading step as ordinary harvesters, so both earn the bonus. None of
this has been compared with the original game, and the truncation is an
OpenYR choice.

A factory plant (`FactoryPlant=yes`, NAINDP in the installed rules)
charges its owner a share of each order instead of the full price. The
five shares are `InfantryCostBonus`, `UnitsCostBonus`,
`AircraftCostBonus`, `BuildingsCostBonus` and `DefensesCostBonus`. The
installed plant charges .75 for vehicles and 1 for the other four, and
this engine has no aircraft queue, so the aircraft share is read but
unused. The sidebar tooltip and the queue both use the discounted
price. Build time does not shorten, because the queue keeps the ticks
the full price bought. An order keeps the price from the tick it was
queued, so building or losing a plant in between changes nothing for
work already queued, and cancelling refunds only what that order drew,
never more than it cost. A plant needs no power although the type says
`Powered=true`, as the ModEnc page on `FactoryPlant` describes. One
plant counts once however many stand, an OpenYR choice that no
installed player can reach, since the type has `BuildLimit=1` and
cannot be captured. None of this has been compared with the original
game.

Cloning vats (`Cloning=yes`, NACLON in the installed rules) copy each
infantry unit their owner trains at a barracks. Every standing vats
of that owner makes one copy on the same tick as the original, in
building id order, with the same type and health, and costs nothing.
The copies stack without a limit, which the Cloning vat page on the
Command and Conquer Wiki states directly. A vat with no free exit
loses only its own copy, and vehicles are never copied. Low power does
not stop the vats, which ModEnc reports of the original. Infantry
under a `BuildLimit`, such as Tanya and Boris, are copied as well,
because the copy is not a new order and the limit counts orders and
living units rather than births. That last point is an OpenYR choice.
The vats play their `CreateUnitSound`, `CloningVatsCreate` in the
installed rules, when a copy leaves, and only when the vats are in
the player's sight. Grinder and reactor entry and exit sounds come
from the `[AudioVisual]` keys `EnterGrinderSound`,
`LeaveGrinderSound`, `EnterBioReactorSound` and
`LeaveBioReactorSound`, under the same sight rule. None of this has been compared
with the original game.

A grinder (`Grinding=yes`, YAGRND in the installed rules) destroys an
own ground unit sent into it and pays that type's `Soylent` to its
owner. The order is the ordinary order for entering a building, and the
cursor is the entry cursor. Infantry and vehicles both go in. A loaded
transport goes in as well and pays for its passengers too, as the [1.001
patch](https://cnc.fandom.com/wiki/Grinder_(Yuri%27s_Revenge)) made it.
Aircraft cannot be sent in. A unit with no `Soylent`, or a value of
zero, pays `RefundPercent` of its `Cost`, as ModEnc describes. Every
ground type a player can train in the installed rules has its own value.
The entry plays `GrinderGrinding` from the sound data. None of this has
been compared with the original game.

A bio reactor (`InfantryAbsorb=yes`, YAPOWR in the installed rules)
takes own infantry through the same entry order, up to its
`Passengers` count, five in the installed rules. Each soldier inside
adds `ExtraPower`, 100 in the installed rules, to the power its owner
produces, on top of the building's own `Power`. The extra power does
not scale with the building's health. Soldiers inside can be sent out
again with the ordinary evacuation order, and they walk out beside the
building when it is sold, destroyed or captured. A full reactor
refuses more, and enemy soldiers and vehicles cannot enter. A deployed
soldier has to pack up before going into either building. Entry and
exit play `BioReactorEnter` from the sound data. The capture ejection
is an OpenYR choice. None of this has been compared with the original
game.

## Manual gathering orders

A resource click chooses the first deposit of a trip (#1584). In the
authored scene the miner starts at (17,17). Clicking gems at (20,17) used
to turn it towards nearer ore at (15,17) on tick 3. It now travels east on
that tick and carries a gem worth 50 on tick 64. Repeating the order leaves
the loading timer alone. If another unit exhausts the patch, the gathering
loop searches for another one.

A click during delivery chooses where to gather after unloading. Stop and
manual movement cancel the gathering trip and any queued deposit, keeping
the load (#1585). Ctrl+H resumes automatic gathering. A full miner goes to
a refinery first. These are OpenYR input rules. The original timing and
behaviour during unloading have not been measured.

## Reachable ore in new matches (#1830)

Nobody has measured how the original game chooses among ore a harvester
cannot reach. The rule in this section is an OpenYR choice.

In a new match a harvester that looks for ore takes the nearest it has a way
to. Nearest means what it meant before, a straight line with the same ties,
so a match where every patch can be reached plays exactly as it did. The rule
covers new harvesters, ones that have just unloaded and ones whose patch has
run out, on both sides, and the slaves of a Slave Miner. Only ground and
buildings count. Other units in the way do not.

It checks the way again on every tick while it drives, so a harvester whose
way closes turns to other ore. That goes for ore named by an order as well.
The check is a lookup in the map of connected areas (#1828).

A player's harvester uses the real map too. It always drove out to ore its
player had not seen, and with only known ground to go by it stood still at
the base on three of ten installed maps, or for good beside a building nobody
had seen. An order still takes only ore the player can see, and says nothing
about buildings in the way that the player has not seen.

With no ore in reach a harvester takes any load home and waits. After 150
ticks it looks again, and it looks at once when it is told to harvest. A
harvester that was stopped stays stopped.

New matches store a boolean for this rule, with its own tag in the hash. A
save without it chooses ore by distance alone and keeps its bytes and hash,
and a restart keeps the saved rule. A wait of 1 to 150 ticks is only valid on
a harvester in a save with the rule.

These are the credits that harvesters brought in on ten installed maps in
9,000 ticks. Two computers played beside an idle player, with three seeds for
each map.

| Map | By distance | By reach |
| --- | ---: | ---: |
| INVASION | 8,000 | 14,000 |
| AMAZON | 13,500 | 21,000 |
| XMP26S6 | 28,500 | 32,500 |
| The other seven | 140,625 | 140,625 |

A player with no opponent, who sent the first harvester out and did nothing
else, earned 38,650 on the ten maps together, the same on each map with and
without the rule. A tick of the EB1 match took 38 microseconds on average with
the rule and 37 without. The ignored tests in
`crates/yr-app/src/session/idle_miners/measure_reachable.rs` print these
numbers.

## Superweapons

`Rules::load` registers superweapons from `[SuperWeaponTypes]`, then any
extra ID granted by a building through `SuperWeapon=` (`TechnoType.super_weapon`).
Retail registers 12, all with sections. The `[IonCannonSpecial]` section
exists in the file but is commented out of the list and granted by nothing,
so it stays unregistered. `SuperWeaponType` keeps the retail keys typed
where the reading is unambiguous (`RechargeTime=` minutes and `Range=` cells
as exact decimals, first-character booleans, `WeaponType=`/`PreDependent=`
as references) and verbatim where the engine meaning is unverified
(`Type=`, `Action=`, voice and sound names). Retail `PreDependent=ChronoSphere`
on `[ChronoWarpSpecial]` names no registered superweapon; the value is kept
as written. A listed or granted superweapon without a section is a warning.
`GATECH`, `NATECH` and `YATECH` grant `ForceShieldSpecial`, whose
`Type=` is `ForceShield`. `[General]` holds `ForceShieldRadius=4` cells,
`ForceShieldDuration=500` frames and `ForceShieldBlackoutDuration=1000`.
The superweapon itself has `RechargeTime=5` and `IsPowered=true`.
`Rules` stores those `[General]` integers when they parse. Charging and
firing live in the simulation (`docs/formats/save.md`). Known answers
live in `crates/yr-rules/tests/retail.rs` (`NAMISL` grants `NukeSpecial`,
`GACSPH` grants `ChronoSphereSpecial`, `GADUMY` grants `ChronoWarpSpecial`)
and in `installed_rules_name_the_force_shield_values`. Inspect with
`mix-dump rules <gamedir> [ForceShieldSpecial]`.

## Device clocks (#687)

A living, unpacked building grants its registered `SuperWeapon` to its
owner. The first provider kind in the match sets the rules for a shared
`Type`. The clock advances once after combat, including the grant tick.
Another provider keeps that owner's progress. Losing the last one discards
it. A new owner starts a separate clock. As for the Force Shield, multiply
`RechargeTime` by 900 and truncate to ticks. These timings and the order
of operations have no original match comparison.

[ModEnc on IsPowered](https://modenc.renegadeprojects.com/IsPowered)
describes a pause and loss of use on low power. A shortage or a shield
blackout pauses powered clocks and refuses a full one until power is back.
A [Yuri's Revenge guide](https://gamefaqs.gamespot.com/pc/476890-command-and-conquer-red-alert-2-yuris-revenge/faqs/18220)
agrees. It tells Soviet players to use the Iron Curtain before the Force
Shield, because afterwards there is no power to use it. The Force Shield
follows the same rule in matches that have these clocks, and older saves
let it fire on low power. Clearing Superweapons disables the dedicated
`DisableableFromShell` devices without renumbering production slots.
The shield keeps its own charge and lab rules. Support powers can remain
available. Only implemented orders get a button.

### Psychic Reveal

[The Yuri structures guide](https://cncnz.com/games/yuris-revenge/yuris-structures/)
describes clearing shroud. Use `[CombatDamage] PsychicRevealRadius` for a
circle clipped to present map cells. The installed value is 15, and
[ModEnc](https://modenc.renegadeprojects.com/PsychicRevealRadius) gives 10
as the most the engine reaches, so 10 is used. A valid click needs a
viewpoint, even on unexplored ground. Only the issuer gets current sight
for the firing refresh. Explored cells remain under the match's existing fog policy. The
local activation cue comes from `[AudioVisual] PsychicRevealActivateSound`.
The one-refresh duration, shape and first recharge tick on firing are
choices pending a comparison.

### Iron Curtain

[The Soviet structures guide](https://cncnz.com/games/red-alert-2/soviet-structures/)
describes temporary protection and infantry deaths. The integer part of
`Range` sets a square half-width. Test each ground vehicle and foot unit's
cell and each building's nearest foundation cell, regardless of side.
Foot units die without an armour roll. Aircraft and occupants are outside
the field. Cover starts before combat on the order tick and lasts
`[CombatDamage] IronCurtainDuration` ticks. Another hit from a curtain
refreshes it. Sale, explicit removal and changing to another object end it.

The colour comes from `[AudioVisual] IronCurtainColor`. Its installed
`[ColorAdd]` entry adds no colour. Halve body channels before the addition,
leaving shadows and pick IDs unchanged. The curtain takes precedence when
both shields apply. `IronCurtainInvokeAnim` and `WeaponNullifyAnim` select
animations and their art `Report` sounds. Gate them by sight. The field
shape, exemptions, stacking, exact ticks, blending, sound audience and
shared attack cursor are choices without an original comparison.

### Public timers

[The Soviet guide](https://cncnz.com/games/red-alert-2/soviet-structures/)
describes a public countdown, warning and revealed installation. Use
`ShowTimer` to make every provider foundation visible to all viewpoints.
Give neighbouring cells no extra sight. A lost foundation stays explored.
Compare standing providers before orders and after combat. The first one
per owner and type starts a warning, including after capture. Additional
providers share the clock. The display rounds up to whole seconds at match
speed and marks a clock on hold, full or not. ModEnc says that the text
has its owner's colour and blinks once charged, which is not drawn yet.

The warning label lasts three seconds and a matching detection entry in
`EVAMD.INI` supplies speech. The weather device has no confirmed detection
line. Its visual notice and timer still appear. Presentation state is
cleared on load. The original warning audience, duration, timer rounding,
reveal extent and capture behaviour have not been measured.

## Force Shield (#687)

A living finished building whose type names a `Type=ForceShield`
superweapon gives its owner one charge. Extra labs do not add a second
charge. The recharge lasts `RechargeTime` minutes, converted at 900 ticks
per minute with the same integer maths as build times. That conversion is
an assumption. With `IsPowered=true` the charge pauses, without losing
progress, while the owner is low on power, and in new matches it cannot be
used until power is back (see Device clocks).

`FireForceShield` carries the owner and a target cell. The simulation
refuses the order unless the charge is ready, a lab still stands and one
of the owner's buildings covers the cell. A refused order keeps the
charge. Firing covers the owner's own buildings whose footprint has any
cell within `ForceShieldRadius` Chebyshev cells of the target. Units are
not covered. Cover lasts `ForceShieldDuration` ticks,
counting the firing tick. A covered building loses no health from a
direct hit, area damage or a death explosion. Selling, capture, repair
and a destroy order still work. Capture leaves the remaining cover on
the building.

After firing, that owner's produced power counts as zero for
`ForceShieldBlackoutDuration` ticks, so the existing low-power path
slows production and takes powered defences offline. Recharge stays at
zero through the blackout, then starts again. Losing the last lab drops
the charge. Cover already up runs to its end.

The [game manual](https://archive.org/stream/Command_Conquer_RED_ALERT_2_YURI_S_REVENGE/Command__Conquer_RED_ALERT_2_YURI_S_REVENGE_djvu.txt)
says the shield "can be used on any friendly structure or group of
structures, including those of an ally". The
[Ares notes](https://ares-developers.github.io/Ares-docs/new/superweapons/types/protect.html)
give a building of the own team as its required target and as what it
covers. No OpenYR match has allied sides yet, so every other owner is
refused and left uncovered. Allied cover has to come with them. The
original recharge length and the shape of the area have not been
measured.

The player fires it from the sidebar. While the player owns a standing
lab the button is the first entry of the Defences list only, ahead of
the defence production slots, and it scrolls away with the first row.
The Structures, Infantry and Vehicles pages are unchanged. Three
sources settle the place. The
[VERA20k sidebar work](https://github.com/YuriPlanet/vera20k/pull/5952)
says that in stock Yuri's Revenge support powers and superweapons share
the right tab for defences with walls, turrets and tech defences. The
[Phobos user interface notes](https://phobos.readthedocs.io/en/latest/User-Interface.html)
number the tabs 0 buildings, 1 arsenal, 2 infantry and 3 vehicles.
[ModEnc Cameo Sorting](https://modenc.renegadeprojects.com/Cameo_Sorting)
gives a superweapon priority over a non-superweapon cameo, the faster
recharge first among superweapons, so the shield leads its list. The
button is modelled as an entry of that list, so drawing, hit testing,
scroll limits and the arrows all read the same entries, and production
slot ids never change. A lab alone enables the Defences tab even when
nothing else can be built there. The installed rules name the cameo
through `SidebarImage=FORCICON` on `ForceShieldSpecial`, and
[ModEnc SideBarImage](https://modenc.renegadeprojects.com/SideBarImage)
lists `FORCICON` for the Force Shield, so the button decodes that SHP
through the production cameo path. Without installed art it draws a
simple authored fallback. While charging, the production clock covers
the cameo, with a thin progress bar when no clock sheet is present.
When the charge completes the button shows the existing `Ready` label
and the Defences tab flashes for `FlashSidebarTabFrames=120` ticks.
[ModEnc FlashSidebarTabFrames](https://modenc.renegadeprojects.com/FlashSidebarTabFrames)
gives that meaning. The comment beside the installed value says a missing
one flashes always and 0 never does. The count is not saved, so loading a
match with a ready shield flashes the tab again. The rhythm of the flash and the exact look of the clock and
the ready state in the stock game are still unmeasured.

Clicking a ready button starts targeting, stops the camera following a
unit and ends repair, sell, placement and attack-move. Starting any of
those ends targeting, and so do a build tab, losing focus and the keys
that select units or give an order. The next left click on the map sends
`FireForceShield` with the player's own owner, never another side, because
the simulation trusts that owner. Pressing the right button cancels at
once, even if the pointer then moves, and so does Escape. The charge stays
intact. A click on the sidebar or radar cancels instead of firing at the
cell under the panel. Scrolling keeps targeting. Until the shot reaches the simulation on the next tick,
clicking the button again does nothing. Losing the lab or the charge ends
targeting on the next tick. A click off the map, on bare ground or on
somebody else's building keeps the player in targeting, because the
simulation would refuse it and keep the charge. A click on a roof counts
as that building. Targeting is presentation state and is not saved.

`DisableableFromShell=yes` on the superweapon is now wired to the
Superweapons checkbox in Skirmish setup, at its existing row. Turning it
off starts a match with no Force Shield table. The choice defaults on.
The installed `[Skirmish]` settings in `RA2MD.INI` carry
`SuperWeaponsAllowed=yes`, and the dialog settings carry no off default,
so on matches the original. The choice is stored in the match config
only when it is off, so saves from before the choice load and re-encode
byte for byte, and a match with it off stays off across a save and a
restart. The checkbox starts a new match only. Loading a saved game
from the front menu keeps the save's own shield choice and cameo, with
the box either way.

The presentation values are also read through `yr-rules`:
`[General] ForceShieldInvokeAnim=FORCSHLD`,
`[General] ForceShieldPlayFadeSoundTime=75`,
`[AudioVisual] ForceShieldColor=6` indexing into `[ColorAdd]`, and
`StartSound=ForceShieldStarting` and `SpecialSound=ForceShieldFading` on
the `Type=ForceShield` superweapon. `[ColorAdd]` stores RGB565 additive
entries (`0..=31`, `0..=63`, `0..=31`) in first-seen key order, bounded
to 256 unique entries; index 6 is `HighBlue=0,0,24`. Invalid entries
stay `None` in their slot so later indices do not shift, and out-of-range
indices disable the tint. See `docs/formats/cursors.md`,
`docs/formats/effects.md` and `docs/formats/audio.md` for the cursor,
animation, building tint and sound policies. Computer player use remains
separate work.

## AI teams

`AIMD.INI` is separate from the rules pair. `AiData::load` reads
`[TaskForces]`, `[ScriptTypes]`, `[TeamTypes]` and `[AITriggerTypes]`.
Script steps and the trigger columns after the team id stay verbatim.
The file records those numbers and does not define the orders they cause,
so loading them does not issue an attack. Retail Allied Bombard - E1 is the
known answer (`docs/formats/ai.md`).

## Sound data (soundmd.ini)

`SoundData::load` reads `soundmd.ini` separately from the rules pair. Events
register from `[SoundList]` in list order, then sections the list never
names. Retail gives 819 events, all with sections: `KirovVoiceDie` is
listed twice and kept once, and `[GuardianGiUnDeploy]` is reachable only
as an unlisted section. `[Defaults]` supplies fallback volume, limit,
range, minimum volume, priority and `Type=` tokens. Per event, `Sounds=`
keeps its file stems verbatim (including the leading `$` marker, whose
playback meaning is unverified), `Control=`/`Type=` stay token lists, and
`Delay=`/`FShift=` keep the first and last integer written (one value
reads as both bounds). One retail section spells `MinVol=` instead of
`MinVolume=`; both spellings load. This is data only: the live audio path
still resolves its cues through `EVAMD.INI` and the audio bank, and wiring
these events into playback is follow-up work. Inspect with
`mix-dump rules <gamedir> [GISelect]`.

## Not yet modelled

- Ares-style `Inherit=`/`+=` (not vanilla).
- Engine defaults per key, animations, terrain/overlay types, and
  map-specific sections.

## Radar presentation flags

`TechnoType` carries optional `Radar=` and `RadarInvisible=` booleans through
the existing INI first-character boolean parser. The sidebar reads them
from the merged rules. Radar providers are matched by owned building kind
and gated by the player's actual power balance, independently of enemy
power. These are presentation metadata and do not alter simulation hashes
or save compatibility. Retail providers, transition art, tests and remaining
comparisons are recorded in [radar presentation](radar.md).

## Weapon beam fields (#1805)

`WeaponType` parses `IsLaser=`, `LaserDuration=`, `LaserInnerColor=`,
`LaserOuterColor=`, `LaserOuterSpread=`, `IsHouseColor=`, `IsElectricBolt=`,
`IsAlternateColor=` and `IsRadBeam=`. `WarheadType` parses `Temporal=`, and
`Globals` parses `[Radiation] RadColor=` and `[AudioVisual] ChronoBeamColor=`.
RGB triples require three comma-separated integers in `0..=255`; missing,
out-of-range or malformed values stay `None` and cause `BeamStyle` resolution
to draw nothing.

In the installed `RULESMD.INI`, every `IsLaser=yes` weapon sets
`LaserDuration=15`, `[Radiation] RadColor` is `0,255,0`, `[AudioVisual]
ChronoBeamColor` is `128,200,255`, and `[ChronoBeam]` sets `Temporal=yes`.
Every installed beam weapon uses an `Inviso=yes` projectile. These fields are
presentation metadata and do not change simulation hashes or saves. Details of
rendering, caps and uncalibrated choices live in
[weapon beams](effects.md#weapon-beams-1805).

## Build limits (#1815)

`TechnoType.build_limit` parses `BuildLimit=` as an optional signed integer.
Missing and unparseable values stay `None` (unlimited). In the installed
`RULESMD.INI`, nine buildings (`NAIRON`, `GACSPH`, `GAWEAT`, `NAMISL`,
`NACLON`, `GAOREP`, `NAINDP`, `YAGNTC`, `YAPPET`) and three infantry
(`YURIPR`, `TANY`, `BORIS`) set `BuildLimit=1`.

The simulation resolves `BuildLimit=` for each defined kind in a new match
after the setup fingerprint, clamping signed values to `-i32::MAX..=i32::MAX`.
Enforcement belongs to `yr-sim`, so clicks and repeated commands in the same
tick meet the same check. Computer players are not held to build
limits, so their production choices stay unchanged.

The rules follow [ModEnc BuildLimit](https://modenc.renegadeprojects.com/BuildLimit)
as summarized in #1815. None of this behaviour has been compared against the
original game.

- A positive limit caps what the human player owns plus what is in their
  production queues (queued, actively building, on hold, or a finished
  structure waiting to be placed). Owned entities count live field units,
  units walking or rolling out of a factory, deployed infantry, transport
  passengers, garrison occupants, standing buildings, and structures currently
  packing. A construction vehicle deploying into a yard or a yard finishing
  packing changes kind, so each kind is counted separately. Only ordinary
  construction (`Command::Produce`) is refused. At the limit the sidebar icon
  stays visible and dark, refuses new orders, and plays no accepted-order EVA
  line. While that type is being built the icon shows its clock instead, a
  finished structure can still be placed, and a right click still holds or
  cancels. Cancelling, selling, or losing an owned copy opens
  construction again on the tick the count drops below the limit. Selling
  removes a structure immediately in `yr-sim`, and temporary control (mind
  control) is not yet implemented, so ownership counts `owner` directly.
- ModEnc notes an unexpected limitation in the original game where the last
  copy of a limit above one cannot be queued in a row with the others. OpenYR
  does not reproduce that limitation and allows queueing up to the full limit.
- Capturing an enemy building with an engineer is allowed past `BuildLimit=`.
  An order already in the player's queue when a capture pushes ownership past
  the limit stays in the queue, finishes, and can still be placed; no new
  order is accepted until total owned plus queued drops below the limit.
- A negative limit counts how many copies the human player has completed
  during the match (unit rollout via `Event::Produced` and structure
  placement via `PlaceProduced`) plus any copies currently in the queue.
  Cancelling before completion or placement does not spend the cap. Captures,
  starting forces, map spawns, deployments, and free units do not increment
  the negative completion counter. Once completions reach the magnitude of
  the limit and no order remains in the queue, the sidebar icon disappears
  permanently even if built copies are later lost or sold.
- A zero limit refuses all human construction and never shows a sidebar icon.

Owned counts for positive limits are cached on first use, so redrawing the
sidebar scans units and buildings once rather than once per icon. The cache is
cleared at the end of each tick. Within a tick it is cleared before an order
that follows any command outside the queue, since that command may have changed
what is owned.

The sidebar and the announcer judge an order before the tick runs, from the
orders and sales still waiting (`QueuePreview`). They do not foresee a vehicle
that deploys in that same tick. If its structure has a limit, a click can be
taken and spoken and then refused by the simulation. No installed type is
affected.

## Structure turret rules (#1818)

`TechnoType` parses structure turret presentation metadata into
`turret: Option<BuildingTurret>` when `Turret=yes`, `TurretAnim=` is present
and the art section sets `NewTheater=yes`: `TurretAnim`, `TurretAnimIsVoxel` (default `false`),
`TurretAnimX`, `TurretAnimY`, and `TurretAnimZAdjust` (all default `0`).
Values are validated as hostile input: `TurretAnim` must be non-empty,
at most 64 bytes, and ASCII alphanumeric plus `_` or `-`; `TurretAnimX` and
`TurretAnimY` must satisfy `abs <= 512`; `TurretAnimZAdjust` must satisfy
`abs <= 4096`. Any out-of-range or malformed field drops the turret spec so
the base structure still loads cleanly.

In the installed `RULESMD.INI`, eight structures carry a valid spec:
`CAEAST02`, `CAOUTP`, `GTGCAN`, `NAFLAK`, `NALASR`, `NASAM`, `YAGGUN`, and
`YAREFN`, all with `TurretAnimIsVoxel=true`. `ATESLA` and `TESLA` set
`Turret=no` and `TurretAnimZAdjust=-100` without `TurretAnim`, so they
resolve to `None`. The `TurretAnim` fields are presentation-only and do not
alter simulation hashes or saves. See [structure turrets](vxl.md#structure-turrets-1818).

### Structure guns that turn before they fire

In a new match a structure's gun turns towards its target and holds its fire
until it points there.
[ModEnc on `ROT`](https://modenc.renegadeprojects.com/ROT) says the value is
the rate of turn of the object and its turret, that buildings turn at once at
`ROT=0`, and that 0 is the default.
[ModEnc on `Turret`](https://modenc.renegadeprojects.com/Turret) says it
defaults to yes on structures. So a structure's gun turns when `Turret` is not
`no` and `ROT` is above zero.

The guns share the clock of the hulls in
[vehicle movement](#vehicle-movement-885-to-888), the measured variant of new
matches included. Only its value at `ROT=5` was ever timed, on a vehicle. The
others are the older estimate of four fifths.

| Structure | `Turret` | `ROT` | Units a tick | Ticks to the first shot after a quarter turn |
| --- | --- | ---: | ---: | ---: |
| `NALASR`, `YAGGUN` | yes | 10 | 8 | 8 |
| `GAPILL` | not given | 10 | 8 | 8 |
| `NASAM`, `NAFLAK` | yes | 8 | 6 | 10 |
| `GTGCAN` | yes | 1 | 1 | 60 |
| `CAEAST02` | yes | 3 | 2 | silent in OpenYR |
| `CAOUTP`, `YAREFN` | yes | not given | at once | 1 |
| `TESLA`, `ATESLA` | no | not given | at once | 1 |

The Pillbox waits for a gun that is not drawn. The pages say so and nobody has
watched for it in the original game.

The pages do not say how the turn and the fire control fit together. These
are choices, and none has been compared with the original game.

- A gun may fire from 4 units or less off its target, which is 5.6 degrees.
  A target that keeps crossing can stay a few units ahead of a slow gun, so
  a small miss is allowed. It is kept small because the drawn barrel points
  where the simulation does.
- The turn and the shot can share a tick, so a turn of one unit or none
  delays nothing. An exact half turn goes clockwise, as a hull does.
- A gun chooses the nearest target as before, and then keeps it until it has
  fired at it. It gives the target up when it cannot hit it any more, because
  it died, left the range, came inside the minimum range, went out of sight
  or changed sides. An order replaces it at once. Units of the original game
  are known to stay on a target, but that is common knowledge and no
  measurement.
- The reload goes on while the gun turns. The gun chooses its next target on
  the first tick of the reload, and has the rest of it to come round.
- A burst that has begun goes on without another check. The gun keeps
  turning between its rounds.
- When the target dies, leaves the range or joins the owner, the gun starts
  on the next one from where it is. Without a target, or without the power it
  needs, it stays where it points.
- A gun does not prefer a target it already points at.
- A captured gun keeps its heading. It loses its orders and its reload, as
  it did before.
- The timer of a gattling rises while a target is in range, so also while the
  gun turns.
- A target exactly on top of the gun has no bearing. The gun fires at it
  without turning.

More targets should not mean fewer shots. The table counts the shots of one
gun at vehicles that drive about within 8 cells of it, over 12 runs of 1,200
ticks. The first line of each pair chose the nearest target again on every
tick, and the second one keeps its choice. Choosing again during the reload
only gave 498 shots for the last gun and four targets.

| `ROT` | Reload | Choice | 1 target | 2 | 4 | 8 | 16 | Without turning |
| ---: | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 120 | every tick | 91 | 86 | 81 | 95 | 93 | 120 |
| 1 | 120 | kept | 91 | 84 | 87 | 81 | 83 | 120 |
| 8 | 40 | every tick | 355 | 332 | 313 | 310 | 304 | 360 |
| 8 | 40 | kept | 355 | 354 | 355 | 352 | 353 | 360 |
| 10 | 26 | every tick | 552 | 517 | 484 | 459 | 455 | 552 |
| 10 | 26 | kept | 552 | 549 | 550 | 549 | 550 | 552 |

A gun with `ROT=1` needs up to 124 ticks for the way to its next target,
which is longer than its reload. With one target it is on the way already.
In a crowd of 8 or more the other choice gave it more shots, because some
target was always in front of it.
A target that circles as fast as the gun turns, or faster, can still escape
it. The gun follows it and ignores others until it fires or the target can no
longer be hit. No match has shown this yet.

The Grand Cannon is the slowest gun. A vehicle drives past south of an
installed cannon that starts out pointing north, and then drives back. Speed
10 is the fastest vehicle on the ground. The cannon reloads for 120 ticks.

| Speed | Closest, in cells | Shots, first pass | Shots, way back |
| ---: | ---: | ---: | ---: |
| 7 | 4 | 2 | 3 |
| 7 | 12 | 1 | 2 |
| 10 | 4 | 1 | 2 |
| 10 | 12 | 0 | 1 |

The turn rate decides these counts and the tolerance hardly does. Limits of 0,
1, 2, 4 and 8 units all gave this table, and 16 added one shot in the last
row. The cannon misses the first pass there because the vehicle has left its
range before it comes round.

The rate is part of the match. An older match has no rates in its gun table,
so it keeps its bytes and hash, its guns point at once, and a restart does not
add any. `TurretRotateSound` on the cannon is not played.

### Guard pursuit

`CanApproachTarget=no` on `MGTK` keeps the Mirage Tank from driving toward a
target it found on guard. It still fires at a target in range. The
[`CanApproachTarget` reference](https://modenc2.markjfox.net/CanApproachTarget)
describes the guard behavior. The comment on the key in
[`rulesmd.ini`](https://gist.github.com/Mirage-Zero-Nine/0c2df4046c279a15ee1f80e6d1608e7d)
exempts an explicit Attack mission.

In a new OpenYR match, a unit with the rule drops its guard target when it
leaves weapon range or a wall comes between them. On attack-move it resumes
moving to its destination.
An explicit attack on a unit, building or ground point can still approach it.
Types with the key absent or set to `yes` use the normal pursuit rules.
Authored tests cover the range boundary, a retreating target, explicit orders
and a save while tracking a target. The treatment of attack-move and the tick
on which an idle guard drops a target still need an original-game comparison.

### Vehicle guns that turn before they fire

In a new match a vehicle turns its gun at `ROT` and holds its fire until the
gun points at the target (#1784). `Turret=yes` turns the turret. A fixed gun
turns the whole hull. The clock, the 4 units of tolerance, the half turn, the
burst, the reload, the gattling timer and the target on top are the same as
for [structures](#structure-guns-that-turn-before-they-fire), in the same
code. `ROT=5` is 5 units a tick, so a half turn takes 26 ticks and the first
shot after a quarter turn leaves on tick 12.

[ModEnc on `OmniFire`](https://modenc.renegadeprojects.com/OmniFire) says that
a weapon with it fires without turning to its target, whatever way the unit
or its turret faces. Such a weapon needs no aim here and turns no hull. An
elite's missile has an identity of its own and is free of aim with the weapon
that launches it. The installed rules have 16 such weapons, which are
`ASWLauncher`, `BlackHawkCannon`, `BlackHawkCannonE`, `BlimpBomb`,
`BlimpBombE`, `BlimpBombEffect`, `ChaosAttack`, `CruiseLauncher`, `DiskDrain`,
`DiskLaser`, `DiskLaserE`, `DredLauncher`, `HornetLauncher`, `Medusa`,
`MedusaE` and `MultipleMindControlTank`. None of the structures above fires
one.

| Vehicle | Gun | `ROT` | First shot after a quarter turn |
| --- | --- | ---: | ---: |
| `HTNK`, `MTNK`, `APOC`, `FV`, `SREF`, `TTNK`, `HTK`, `HARV` | turret | 5 | 12 |
| `YTNK` | turret | 10 | 8 |
| `V3`, `TNKD`, `MGTK` | hull | 5 | 12 |
| `CAOS`, `MIND`, `DRED`, `AEGIS` | needs no aim | 40, 5, 1, 1 | 1 |

These are choices as well, and none has been compared with the original game.

- Hull and turret turn on their own. A turret follows the target of an order
  while the vehicle drives, in range or not, so it can be round on arrival.
- Without a target the turret goes back to the front of the hull at its own
  rate. It does not wait first.
- A fixed gun turns the hull once the target is in range. The vehicle stops
  the turn of its drive there and starts from that heading.
- The second missile of a pair leaves without another check.
- A repair arm turns to what it repairs, like a gun.
- Infantry, aircraft, and vehicles without a `ROT` point at once, as before.
  Ships turn like other vehicles.

Vehicles keep the target they have, so two targets that trade places do not
stop them. The scripts of computer teams were the exception. They pick the
nearest target again on every tick, and two targets that traded places every
other tick got no shot at all in 400 ticks. A script now leaves a vehicle the
target it chose until the next shot, as long as the vehicle can hit it and
the same step of the script could choose it. A team sent against structures
gives up a unit at once. A shot ends the choice whatever the gun or the rank
is afterwards, and so does any other order or the loss of the target. A burst
or a pair of missiles that has begun goes on first, also with a weapon that
needs no aim. Between shots such a weapon leaves the script free to choose on
every tick.

A target can stay ahead of a gun by circling a little faster than the gun
turns. On a perfect circle at 5.06 units a tick a gun with `ROT=5` waited
1,944 ticks, and closer to 5 it waits longer still. Below its own rate it
catches up, and a faster target meets it coming round the other way. No
vehicle drives such a circle. Against one that drives round corners at Speed
10, one to six cells away, the longest wait was 42 ticks. A gun at `ROT=1`
waited up to 538 ticks there. No installed vehicle has such a gun that needs
to aim.

Six hundred whole computer matches on five installed maps, up to 24,000 ticks
each, were played with the structure rule alone and again with both rules.

| | Vehicles point at once | Vehicles turn first |
| --- | ---: | ---: |
| Matches with a winner | 494 | 508 |
| Median length in ticks | 6,375 | 6,500 |
| Mean length in ticks | 8,164 | 7,960 |
| Shots | 703,535 | 695,655 |
| Units and structures lost | 43,152 | 40,820 |

The same side won 427 of them. In the last 1,000 ticks of the others no unit
spent the whole time on the way to a target, so none went round one for ever.

A new match keeps the weapons that need no aim in its movement profile. An
older match has no such list, keeps its bytes and hash, points its guns at
once, and does not get the list on a restart. A list beside an older clock is
refused, and so is one that differs from the rules in use. What a team chose
is saved with the vehicle, and absent when there is no such choice.

## Guard, scatter and cheer (#1921)

The manuals of
[Red Alert 2](https://gamepedia.cursecdn.com/cnc_gamepedia_en/b/b5/Red_Alert_2_-_English.pdf)
and
[Yuri's Revenge](https://static.wikia.nocookie.net/cnc_gamepedia_en/images/8/8e/Red_Alert_2_-_Yuri%27s_Revenge_-_English.pdf)
list three orders on keys. `G` guards the place where the selected units are,
`X` scatters them so that they avoid being run over, and `C` makes the
infantry cheer. Ctrl+Alt and a click on a place, a unit or a structure guards
that. Units on guard attack what comes near and "then return to their
original position", and other units do not come back.

| Key | What a new match uses it for |
| --- | --- |
| `GuardRange` of a type | the area below, and without it the range of the primary weapon |
| `CanPassiveAquire=no` beside a `GuardRange` | the unit attacks on its own, but only on guard |
| `GuardAreaTargetingDelay` in `[General]` | ticks from one look for a target to the next |
| `GuardModeStray` in `[General]` | how far a guarded unit gets before its escort follows |
| `MaximumCheerRate` in `[General]` | ticks from one cheer to the next |
| `CheerSound` in `[AudioVisual]` | the sound of a cheer |
| `PlayerScatter` in `[CombatDamage]` | idle units of the player that are hit step aside |

The area follows the formula that ModEnc gives for
[`DefaultToGuardArea`](https://modenc2.markjfox.net/DefaultToGuardArea),
which is 1.1 times the smaller of 16 cells and twice the `GuardRange`. It is
never smaller than the range of the primary weapon, which ModEnc also names
as the default of [`GuardRange`](https://modenc2.markjfox.net/GuardRange). A
type without a primary weapon uses its secondary one.
[SRN's guide](https://gamefaqs.gamespot.com/pc/476890-command-and-conquer-red-alert-2-yuris-revenge/faqs/14539)
says that an Engineer on guard looks five cells further than its four cells of
sight, and nine is its `GuardRange`, so that is its area. The installed
readme, section 3.1, says what an Engineer does there. It repairs "player
owned structures that are damaged into the red" and captures "nearby enemy
buildings". It names no neutral ones, so a guard leaves those alone although
an order can capture them. Another order ends the guard, and so does Stop. An
order that is refused leaves it on.

What the sources leave open are choices, and nothing here has been compared
with the original game.

- A guard takes a target while it is inside its area itself. One that is sent
  to a far place goes there first. It gives a target up that is outside the
  area and out of its weapon's range. Something that it cannot reach, or that
  the player cannot see, it does not go for.
- It looks for a target every `GuardAreaTargetingDelay` ticks and at no other
  time. [ModEnc](https://modenc2.markjfox.net/GuardAreaTargetingDelay) says
  that the key controls "targeting rates in frames, when engaged in guard
  mode". An idle unit looks on every tick, so it can be faster with something
  that comes into range. A wall hides what is out of range.
- It goes back when it has nothing left to do. Somebody pushed more than three
  cells from the place goes back as well.
- An escort stays within `GuardModeStray` of what it guards. The distance to a
  building counts from the nearest cell of it. When the unit or the building
  is lost or changes sides, the escort guards the place where it stands then.
- Ctrl+Alt on an enemy or on something neutral guards the ground there.
- Each Engineer picks another building. A Repair IFV repairs damaged vehicles
  in its area and leaves buildings alone.
- Ships guard like vehicles. Transports and units without a weapon escort and
  hold a place. Miners, slaves, aircraft, and units that are deployed, in a
  bunker, on a dock, unloading or switched off refuse the order. Computer
  players do not use it.
- A scattered unit steps to a free cell beside its own, starting from a random
  one of the eight. It stays where it is when none is free. Any soldier or
  vehicle that is free to move does this. A miner steps off its ore and then
  goes to the nearest ore. One on its way to ore or to a refinery drives on,
  and one at a refinery stays. `Scatter=no` in the installed `[Harvest]` is
  about threats, as
  [ModEnc](https://modenc2.markjfox.net/Scatter) says, so it keeps a miner at
  work only when `PlayerScatter` would move it.
- A cheer needs one living soldier on foot. Every soldier that stands idle
  acts it out, and one that moves, fires or is deployed does not. The limit
  counts for the player and not for each soldier.

A new match keeps the areas, the limits, who is on guard and the time of the
last cheer, as [the save format](save.md) describes. An older match keeps its
bytes and hash, answers the three keys with a notice, and does not get the
orders on a restart. `VeteranAbilities` with `SCATTER` and the scattering of
computer players are still missing.

## Unreachable route checks (#1828)

OpenYR caches derived connected-component labels on `TerrainGrid` so a unit
whose goal cannot be reached rejects the query without searching the map on
every tick. This is an internal OpenYR optimisation and does not describe how
the original game checked routes.

Labels are derived on demand and are never serialised, hashed, compared or
copied into clones. A loaded snapshot or cloned grid rebuilds labels lazily on
first use. Up to seven layers exist: infantry and tracked vehicles share one
layer when their ground-class passability matches and split when land rules
make them differ, ships keep their own layers, and aircraft ignore walls,
buildings and heights while still respecting absent map tiles. Building-aware
and ground-only layers are tracked separately so player obstruction approaches
still walk up to a blocking building while computer units, attackers,
harvesters and legacy matches preserve their exact earlier responses. A unit
standing on a blocked cell checks its eight legal exits (including diagonal
corner passability and height or ramp rules) against the goal label.

Any terrain mutation invalidates the derived cache through a single internal
cache type that owns both the terrain fingerprint and the component layers.
General edits (`cell_mut`), wall overlay toggles (`set_overlay`,
`set_resource` involving `Overlay::Wall`) and movement-profile changes
(`configure_land`, `set_rough_foot`, `reset_movement`) clear every layer.
Building placement and removal (`set_building`) clear only building-respecting
layers when a cell actually flips, leaving ground-only and aircraft layers
intact. Taking an ore or gem bail (`take_bail`) and non-wall resource edits
clear only the terrain hash and leave all connectivity labels valid.

In local release measurements on six installed maps (seed 1, Soviet computer,
built base, 4,500 ticks), passive-player mean tick times dropped from 6.74 ms
to 0.020 ms on `XMP23T4.MAP`, 5.29 ms to 0.036 ms on `XMP30S6.MAP`, 3.62 ms to
0.051 ms on `EB3.MMX` and 2.29 ms to 0.029 ms on `XMP26S6.MAP`. With four
player tanks sent to attack every 3,600 ticks, mean tick times dropped from
10.88 ms to 0.033 ms on `XMP23T4.MAP`, 8.48 ms to 0.027 ms on `XMP30S6.MAP`,
7.34 ms to 0.049 ms on `EB3.MMX` and 3.41 ms to 0.024 ms on `XMP26S6.MAP`. One
relabel measured a median of 0.106 ms on a 200x200 map (`XMP23T4.MAP`) and
0.425 ms on a coherent 277x277 map (0.648 ms on a noisy 277x277 stress map).
Busy 18,000-tick two-computer mobile-start matches changed building footprints
on 10 to 12 ticks. All 25 random 600-tick seeds and all six 18,000-tick
installed maps matched commit `8e158723` in every tick hash, event and saved
byte, including loading snapshots saved by `8e158723`.

## Sight

`Sight` reaches ten cells at most. [ModEnc](https://modenc.renegadeprojects.com/Sight)
says that a higher value works like ten. In the installed rules that concerns
the Yuri Clone, which has 12. New matches use the limit. A save keeps the
numbers it was written with.

## Mind control (#964)

A weapon whose warhead sets `MindControl=yes` takes its target over and does
no damage. Only matches that start with this change have it. In an older
match such a shot still lands for its printed damage of 1.

### Who owns a controlled unit

`owner` is always the side that gives the orders now. Every question about
sides asks that field, such as who may shoot, who is paid, who sees what and
who is still in the match. Only the link remembers the first owner, and only
to hand the unit back.

A link ends when its controller dies, leaves the field, is taken over, trades
its victim for another or loses the power it needs. The victim then goes back
to its first side. If that side has nothing left at all, the victim becomes
neutral. An engineer who captures a controlled building keeps it for good,
and selling one ends its link.

A controlled unit may go into the Grinder of the side that holds it, which
pays that side and ends the link. A controlled soldier may also sit in a Bio
Reactor. The controller is free at once, and the soldier goes back to the
first side on coming out, for whatever reason. The
[Bio Reactor](https://cnc.fandom.com/wiki/Bio_reactor) and
[Grinder](https://cnc.fandom.com/wiki/Grinder_(Yuri%27s_Revenge)) pages
describe both. A controller that enters either one frees its own minds.

### Keys

| Key | Where | Meaning |
| --- | --- | --- |
| `MindControl` | warhead | The weapon takes minds |
| `Damage` | weapon | How many it holds at once |
| `InfiniteMindControl` | weapon | It may hold more and is hurt for it |
| `ImmuneToPsionics` | type | Cannot be taken. Buildings default to yes |
| `OverloadCount`, `OverloadDamage`, `OverloadFrames` | `[CombatDamage]` | Steps of that damage |
| `ControlledAnimationType` | `[CombatDamage]` | Plays over the victim |
| `MindControlAttackLineFrames` | `[CombatDamage]` | How long everybody sees the line |

A warhead also has to touch the armour of the target. That is why a Yuri
Clone, whose warhead has 0% against every building, takes units only, while
Yuri Prime also takes buildings that say `ImmuneToPsionics=no`.

| Type | Holds | Range | Reload |
| --- | ---: | ---: | ---: |
| Yuri Clone `YURI` | 1 | 7 | 200 |
| Yuri Prime `YURIPR` | 1, also buildings | 7 | 200 |
| Psychic Tower `YAPSYT` | 3, needs power | 7 | 100 |
| Master Mind `MIND` | any number | 6 | 10 |

The values are those of the installed `rulesmd.ini`, read on 2 January 2027.
OpenYR names none of them in code. A controller with more minds than the
first step of the overload list takes the damage of its step once per
interval. The installed list costs nothing up to 3, then 50 each 60 frames up
to 6, 100 up to 10 and 500 beyond that.

Public descriptions support these rules. ModEnc describes
[MindControl](https://modenc.renegadeprojects.com/MindControl),
[InfiniteMindControl](https://modenc.renegadeprojects.com/InfiniteMindControl),
[OverloadCount](https://modenc.renegadeprojects.com/OverloadCount),
[ImmuneToPsionics](https://modenc.renegadeprojects.com/ImmuneToPsionics) and
[BuildLimit](https://modenc.renegadeprojects.com/BuildLimit), which counts a
mind-controlled unit for the side that has it. The
[1.001 notes](https://cnc-comm.com/red-alert-2/downloads/patches/yuris-revenge-1.001)
say that all players see the first line, and that a side whose last unit is
taken loses.

### What OpenYR chose

Nothing public settles these points, so they are the simplest sensible
behaviour.

- A controller of one trades its victim only on an order. The old one goes
  home first. One with room for several refuses an order when it is full.
- Without an order a controller looks for units of an enemy, never for
  buildings or neutral ones.
- Shots of one tick resolve in the order of the shooters, after the damage
  of that tick. A controller killed in the same tick takes nobody.
- The victim keeps its health, rank, cargo and passengers and forgets its
  orders. Passengers keep their own side, and the carrier can neither load
  nor unload while somebody holds it.
- A unit at either end of a link enters no transport and takes no place in
  a building to shoot from.
- A controlled Bio Reactor lets its soldiers out first. The installed one
  cannot be taken.
- A controlled construction vehicle cannot deploy and a controlled yard
  cannot pack up.
- A unit that walks out of a door, a slave, a refinery with slaves, an
  occupied building and one under a Force Shield cannot be taken. Neither
  can anything under the Iron Curtain.
- The overload waits one interval before each hit. It does nothing to a
  controller under the Iron Curtain.
- A Terrorist or Demolition Truck under control goes off for the side that
  holds it, and its place is free again. An order at the ground is forgotten
  with every other order when the side changes.

### Psychic waves

Yuri Clones and Yuri Prime deploy to hurt everybody around them. The
secondary weapon has to set `AreaFire=yes`, its warhead `PsychicDamage=yes`
and the soldier `UndeployDelay=`. The wave goes off once, when the deploy
frames end. The soldier then waits `UndeployDelay=` frames and packs up
without an order. Nothing can cut it short except death or a new owner.

Distance weakens the wave through `CellSpread=` and `PercentAtMax=`.
`AffectsAllies=no` spares the side of the soldier. `TypeImmune=yes` spares
its own type on its own side. `ImmuneToPsionicWeapons=yes` spares a type, and
without that key `ImmuneToPsionics=` decides. A psychic weapon without
`UndeployDelay=` makes no wave, and `DeployFireWeapon=` is not read, because
the installed rules never set it. ModEnc describes
[UndeployDelay](https://modenc.renegadeprojects.com/UndeployDelay),
[PsychicDamage](https://modenc.renegadeprojects.com/PsychicDamage),
[ImmuneToPsionicWeapons](https://modenc.renegadeprojects.com/ImmuneToPsionicWeapons),
[TypeImmune](https://modenc.renegadeprojects.com/TypeImmune) and
[AreaFire](https://modenc.renegadeprojects.com/AreaFire).

### Still missing

- The pips that count the minds a controller holds (`PipScale=MindControl`).
- The sparks and the shaking of an overloaded Master Mind.
- The separate line positions of the Master Mind (`AlternateFLH`).
- An IFV with a Yuri Clone or Yuri Prime fires its wave as a single shot.
- Ranks do not make a wave stronger.
- Computers use a controller they own, but do not plan Psychic Towers, do
  not deploy Yuri Clones and do not send a unit they took to the Grinder or
  the Bio Reactor.

None of this has been compared with a running copy of the original game.

```sh
cargo test -p yr-sim --lib mind::
cargo test -p yr-app --bin openyr beam_tests::mind
cargo test -p yr-app --bin openyr roster::minds
```
## Vision structures (#1848)

Three building mechanics alter what each participant sees in new matches.
Older matches omit the vision table and leave these structures passive.

### Spy Satellite (`SpySat=`)

[ModEnc on SpySat](https://modenc.renegadeprojects.com/SpySat) describes
revealing the whole map for the owner except areas hidden by an enemy Gap
Generator, separately from `Radar=yes`, and notes that `SpySat=yes` is not
affected by `Powered=yes` or low power. In installed rules, `GASPYSAT`,
`CACHIG05` and `CANEWY05` all set `SpySat=yes`. OpenYR tracks the building
controller (so garrisoning neutral civilian skyscrapers such as `CACHIG05`
or `CANEWY05` grants the uplink to the occupying side) and keeps the
satellite online across low power and Force Shield blackouts.

While a viewpoint controls at least one live `SpySat=yes` building, every
present map cell is marked explored and visible before enemy Gap Generators
apply. Losing the last `SpySat=yes` building (through destruction, sale,
capture or garrison evacuation) clears the owner's explored layer once,
leaving only current sight from remaining units and buildings. A
[player guide](https://gamefaqs.gamespot.com/pc/476890-command-and-conquer-red-alert-2-yuris-revenge/faqs/14539)
describes this reset. Losing one of several satellites keeps the map
revealed. That guide also lists the satellite among the buildings that stop
without power. ModEnc says otherwise, and OpenYR follows ModEnc.

[ModEnc on SpySatActivationSound](https://modenc.renegadeprojects.com/SpySatActivationSound)
and
[ModEnc on SpySatDeactivationSound](https://modenc.renegadeprojects.com/SpySatDeactivationSound)
name the `[AudioVisual]` sound events (`SpyUplinkOn` and `SpyUplinkOff` in
installed rules). The app plays them only for the human player's own uplink
state transitions, and seeds the current state on load so reloading does not
replay the activation cue.

### Gap Generator (`GapGenerator=`, `GapRadiusInCells=`, `Powered=`)

[ModEnc on GapGenerator](https://modenc.renegadeprojects.com/GapGenerator),
[ModEnc on GapRadiusInCells](https://modenc.renegadeprojects.com/GapRadiusInCells)
and
[ModEnc on Powered](https://modenc.renegadeprojects.com/Powered)
describe a powered shroud field around the structure for rival houses,
overriding an enemy Spy Satellite. Values outside `1..=127` produce no
shroud (matching the vanilla 127-cell ceiling noted on ModEnc).

On every exploration refresh, each active Gap Generator clears both visible
and explored bits in a circular radius around its centre cell for all rival
viewpoints (never for its own controller). Local unit sight, building sight
and temporary Psychic Reveal surveys then draw on top. An enemy unit inside
the circle sees its own sight radius (including the generator itself), and
the ground re-shrouds on the next refresh once the unit leaves or dies.
Because radar reads the player's exploration state, gap-shrouded terrain,
resources, buildings and enemy units disappear from radar too. A low-power
shortage or Force Shield blackout disables a `Powered=true` generator.
ModEnc says that a computer player is not affected, so a gap changes nothing
of what a computer sees.

Deployable `SuperGapRadiusInCells` with `ExtraPower` (both 10 cells on
installed `GAGAP`) remains open. The [C&C wiki](https://cnc.fandom.com/wiki/Gap_generator_(Red_Alert_2))
says that the released game gives the deployed generator no wider shroud, so
only its power use is missing. Gap refresh happens every tick rather than on a staggered
`GapRegenInterval` timer, which is a choice pending an original comparison.

### Psychic Sensor (`PsychicDetectionRadius=`, `Powered=`)

[ModEnc on PsychicDetectionRadius](https://modenc.renegadeprojects.com/PsychicDetectionRadius)
describes detecting enemies aiming inside a radius around the sensor and
drawing a dashed line from each detected enemy to its target in the enemy's
house colour. The same guide says that moves show as well as attacks, and
that neutral units are sensed too. OpenYR checks every living unit of
somebody else whose active target (attack target position, ground attack
point, move destination or guard target) falls within
`PsychicDetectionRadius` cells (up to 127) of any active sensor controlled
by the viewer. It reports each unit once even under overlapping sensors. When `Powered=true`, low power and Force Shield
blackouts disable detection.

The app draws the dashed lines on the tactical viewport after shroud so
warnings remain readable across unexplored ground without granting sight of
either endpoint. `DetectDisguise` waits for disguises. The `[PSIWARN]`
impact warning waits for `MultiMissile` firing.

### Building selection range indicators (#1875)

[Issue #1875](https://github.com/johnnyhuy/openyr/issues/1875) records the
installed radial indicator flags and cites
[ModEnc on HasRadialIndicator](https://modenc.renegadeprojects.com/HasRadialIndicator).
A selected building controlled by the player shows an indicator when
`HasRadialIndicator=yes` and the rules supply a positive radius. OpenYR
looks up the Gap Generator radius, the Psychic Sensor radius and the
primary weapon range in that order. The overlay supports up to 127 cells,
including fractional weapon ranges.

`ConcentricRadialIndicator=yes` displays two rings. The other style
displays an outer ring with a sweeping hand. The renderer projects the
circle at the building's ground height, clips it to the world pane and
shows the nominal range during a power outage. It reads the rule from
the loaded map and has no effect on simulation, saves, or picking.
The colours, sweep cadence and power-outage display are OpenYR choices.
Comparison with the original remains open.

## Shipyards, first ships and naval targeting (#1850)

New matches at roster 5 append the three naval shipyards (`GAYARD`, `NAYARD`,
`YAYARD`) and the first surface or submerged ship for each side (`DEST`,
`SUB`, `BSUB`). Earlier rosters omit them and keep their slot indices,
setup fingerprints, save bytes and hashes unchanged.

### Water placement and naval factories (`WaterBound=`, `Naval=`, `SpeedType=`, `Factory=`)

[ModEnc on WaterBound](https://modenc.renegadeprojects.com/WaterBound),
[ModEnc on Naval](https://modenc.renegadeprojects.com/Naval),
[ModEnc on SpeedType](https://modenc.renegadeprojects.com/SpeedType),
[ModEnc on Factory](https://modenc.renegadeprojects.com/Factory),
[ModEnc on Adjacent](https://modenc.renegadeprojects.com/Adjacent) and
[ModEnc on BaseNormal](https://modenc.renegadeprojects.com/BaseNormal) settle
these rules:

- `WaterBound=yes` or `Naval=yes` on a building restricts placement to tiles
  whose `Float` speed percentage is above 0 and ignores `Buildable`. On the
  installed land rules only water tiles satisfy this, and every footprint
  cell must be flat and free of overlays, buildings and non-air units.
- `Adjacent=12` and `BaseNormal=no` on all three shipyards allow placement on
  water up to 12 cells away from owned `BaseNormal=yes` structures without
  extending the build area from the shipyard itself.
- `Factory=UnitType` with `Naval=yes` hosts the naval production queue
  (`Role::Shipyard`, `Factory::Naval`) separately from the land War Factory
  (`Role::WarFactory`, `Factory::Vehicle`). Shipyards accept water rally
  points and primary-factory selection.
- Vehicles with `Naval=yes` and `SpeedType=Float` use `Loco::Ship`, routing
  only over water and exiting a shipyard into a free water cell. A landlocked
  shipyard holds its completed ship instead of exiting onto land.
- Industrial Plant `UnitsCostBonus` discounts `Factory::Naval` orders as well
  as `Factory::Vehicle` orders because ships belong to `VehicleTypes`.
- The game does not look for water when it fills the sidebar. A map switches
  the three shipyards off in its own rules, with a `TechLevel` of -1, 11 or
  12 ([a modding forum](https://bbs.ra2diy.com/forum.php?mod=viewthread&tid=20433)
  says so). Of the 91 installed maps in the skirmish list, 27 of the 29
  without room for a shipyard do that, and so do 15 with a pond. OpenYR
  follows the map. The other two maps, `XEB1.MAP` and `MonumentValley.MAP`,
  offer a shipyard that has nowhere to go.
- Those maps say nothing of the ships. OpenYR lists a unit before its
  building stands, so it leaves out a ship when the map withdraws the shipyard
  the ship needs.

### Naval and land targeting (`NavalTargeting=`, `LandTargeting=`, `Underwater=`, `Organic=`, `Unnatural=`)

[ModEnc on NavalTargeting](https://modenc.renegadeprojects.com/NavalTargeting),
[ModEnc on LandTargeting](https://modenc.renegadeprojects.com/LandTargeting),
[ModEnc on Underwater](https://modenc.renegadeprojects.com/Underwater),
[ModEnc on Organic](https://modenc.renegadeprojects.com/Organic) and
[ModEnc on Unnatural](https://modenc.renegadeprojects.com/Unnatural) settle
these rules:

- Air targets bypass `LandTargeting` and `NavalTargeting` and stay under
  projectile `AA`/`AG` selection (`TargetRules`), so AA units such as `AEGIS`
  (`LandTargeting=1`, `NavalTargeting=6`) and `HYD` still fire at aircraft.
- `Organic` defaults to `true` on `InfantryTypes` and `false` elsewhere.
- The cell under the target decides which of the two keys counts.
  `NavalTargeting` is for a target on water or beach and `LandTargeting` for
  every other one, a ship on dry land included.
- `LandTargeting=0` allows land targets and `1` forbids them (`SUB`,
  `AEGIS`). `2` fires the second weapon at them, and only on an order
  (`BSUB`, whose missiles need 8 cells of distance).
- `NavalTargeting=0` forbids targets under water and `1` wants the second
  weapon for them. A boat on the surface may be hit by every weapon, and one
  that has [gone down](#diving-submarines-and-the-dolphin-1850) not by
  `NavalTargeting=0`. `1` then falls back to the first
  weapon when there is no second one that works, which is the case for `DEST`
  until its aircraft fly. `2` allows nothing but submarines. `3` fires the
  second weapon at `Organic=yes` and `Unnatural=yes` targets. `4` fires the
  first weapon at organic targets and hovercraft and sets a charge on
  everything else. Nobody sets charges yet, so the guns of Tanya, the SEALs
  and Boris stand in. `5` fires the first weapon at all of them (`SUB`) and `6`
  forbids all of them (`AEGIS`, dogs, Flak Cannon).
- ModEnc lists no 7 and says that other values act like 5. `BSUB` has a 7.
- Secondary weapons with `Inviso=yes` and no bullet, laser or electric bolt
  profile (such as `Sapper`, `Flare` and `VirtualScanner`) are not resolved as
  direct-fire naval secondaries in this slice. Missile secondaries stay in
  `Launchers`.

Ship turn and travel timing, Giant Squid grabs, hover transports, Carrier and Destroyer aircraft spawners, bridges and naval AI
remain later slices and have not been compared with the original game.
[Shipyard repairs](#service-depots-and-shipyard-repairs-1885-1881) have their
own section.

## Aegis Cruiser, Sea Scorpion and Dreadnought (#1850)

Roster 9 adds `AEGIS` for the Allied countries and `HYD` and `DRED` for the
Soviet ones. `AEGIS` needs `GAYARD` and a radar, which is any building listed
in `[General] PrerequisiteRadar`. `HYD` needs `NAYARD` and `NARADR`, and
`DRED` needs `NAYARD` and `NATECH`. A map that withdraws the yard withdraws
the ship. Earlier rosters keep their lists, setup keys, save bytes and
behaviour. The computer does not build the three. One that has a Dreadnought
sends it to attack from afar, because it would otherwise sail on until its
target is too close.

Each ship takes these targets, from its weapons and `NavalTargeting` and
`LandTargeting`:

| Ship | Infantry | Tank | Building | Ship | Submarine | Plane flying | Plane parked |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Aegis Cruiser | no | no | no | no | no | yes | no |
| Sea Scorpion | yes | yes | yes | yes | yes | yes, flak cannon | yes |
| Dreadnought | yes | yes | yes | yes | yes | no | yes |

A parked plane counts as standing on the ground. The Dreadnought refuses
anything inside its `MinimumRange`. The original moves the ship away to fire
([MinimumRange](https://modenc.renegadeprojects.com/MinimumRange)), which
OpenYR does for no launcher yet.

### Firing on the way (`OpportunityFire`, `DistributedFire`, `OmniFire`)

[OpportunityFire](https://modenc.renegadeprojects.com/OpportunityFire) lets a
unit fire while it does something else, such as moving, if it can aim without
turning its body. [OmniFire](https://modenc.renegadeprojects.com/OmniFire)
removes the need to face the target. In a new match a ship with `Naval=yes`,
`OpportunityFire=yes` and a first weapon that is `OmniFire` and launches no
missile fires at the nearest target in range while it sails, and keeps its
course and heading. Of the installed ships that is the Aegis alone. The
Destroyer has `OpportunityFire=yes` too, and the comment beside it says that
this only serves its helicopter, which OpenYR does not have yet. An attack
move still stops the ship to engage. A ship with `CanPassiveAquire=no` picks
nothing. The second round of a burst goes to the target of the first, unless
that one has changed sides.

Vehicles do the same in a new match (#1897). One with `OpportunityFire=yes`
fires on its way if it has a turret, or if its first weapon is `OmniFire`. In
the installed rules these are `MTNK`, `HTNK`, `LTNK`, `YTNK`, `HARV`, `SMIN`
and `MIND`. `TELE` has the key and a turret, but also `CanPassiveAquire=no`, so
it waits for an order. `APOC`, `FV` and `MGTK` do not have the key and fire
only at a standstill. `ROBO` hovers and fires on the move under #1857.

- The hull keeps its course, speed and heading, also while it lines up with
  the next cell. The turret turns to the target at its `ROT`, fires when it
  points there, and goes back to the front when nobody is left.
- The vehicle looks for the nearest enemy in range every
  [NormalTargetingDelay](https://modenc.renegadeprojects.com/NormalTargetingDelay)
  ticks, 27 in the installed rules and where the rules do not say. Values from
  1 to 10,000 are used as they are, and others are moved to the nearer limit.
  Vehicles take turns by their id, so that a large group does not look around
  on one tick. That order is a choice, and the original has not been compared.
- It stays with that target until it leaves range, dies, changes sides or a
  wall comes between them. The original keeps a target in a similar way, but
  the exact moment at which it lets go has not been compared.
- A vehicle that belongs to nobody fires at nobody.
- A harvester also fires while it loads, unloads or waits, and never goes
  after anybody. The ModEnc page names mining as an example.
- An order to attack a unit or the ground comes first, and the vehicle then
  fires at nobody else. An attack-move still stops to fight.
- A Gattling Tank spins up while it fires on its way.

[DistributedFire](https://modenc.renegadeprojects.com/DistributedFire) makes
the Aegis fire one round, pick another nearby target, turn its aim and fire
again, so a group of planes or rockets is spread over at a lower rate of fire.
A target chosen by the player is fired at normally
([wiki](https://cnc.fandom.com/wiki/Aegis_cruiser)). OpenYR does not do this
yet.

The original Aegis also shoots down V3 rockets and ship missiles. Those are
effects here rather than units. Doing it needs missiles that anti-air weapons
can select, with the `Strength` and `Armor` of their `[AircraftTypes]`
section, their own place in saves and the hash, and a burst where one is shot
down, while launchers reload as before and older matches keep missiles that
cannot be touched (#1868).

### Spawned missiles

The missiles of the Dreadnought fly with the `DMisl` keys in `[General]`.
OpenYR reads `Damage`, `EliteDamage`, `PauseFrames`, `TiltFrames`,
`PitchInitial`, `PitchFinal`, `Acceleration` and `Altitude`, and the warheads
in `[CombatDamage]`. It does not model `TurnRate`, `RaiseRate`, `BodyLength`
or `LazyCurve`. `SpawnsNumber=2` and `SpawnRegenRate=80` give two missiles and
the time until each is back. `NoSpawnAlt=yes` draws the model whose name ends
in `WO` while the rack is empty.

In the original a spawned missile goes to the cell under its target and not
to the target
([spawned aircraft](https://modenc.renegadeprojects.com/MissileSpawn_Control),
[forum](https://ppmforums.com/topic-48016/)). New matches do the same for
every launcher, which are the Dreadnought, the V3 and the Boomer with its
cruise missiles (#1900): a unit that drives off is missed, and a target that
dies or is sold leaves the missile to burst there. For a structure that is the
cell in the middle, which is a choice, because the page does not say which one
counts. Missiles in flight go on when their launcher is lost or loses sight of
the target. One not yet launched is lost. In a match saved before #1900 the
missiles of a V3 and a Boomer still follow their target.

[Spawns](https://modenc.renegadeprojects.com/Spawns),
[SpawnRegenRate](https://modenc.renegadeprojects.com/SpawnRegenRate) and
[SpawnReloadRate](https://modenc.renegadeprojects.com/SpawnReloadRate) are the
other keys read. The last one is about what comes back to its ship and says
nothing about missiles. The
[spawn interval](https://modenc.renegadeprojects.com/MissileSpawn_Control) is
fixed in the original: 10 frames where the launcher itself has
`MissileSpawn=yes`, else 20. None of the installed launchers has that key, so
in a new match the second missile of any pair, also that of a Boomer, leaves
20 ticks after the first. Earlier matches keep the one tick they had.

### Sinking and sound

A unit with `Naval=yes` that is neither `Underwater` nor `Organic`, moves like
a ship or a tank and is heavy enough sinks in the original
([SinkingSound](https://modenc.renegadeprojects.com/SinkingSound),
[ShipSinkingWeight](https://modenc.renegadeprojects.com/ShipSinkingWeight)).
On water it then plays its `SinkingSound`, or that of `[AudioVisual]`, in
place of `DieSound`. ModEnc says that `Weight` has to exceed `[General]
ShipSinkingWeight`. The comment in the installed rules says "of this or
greater weight", and the Destroyer, which weighs exactly that, has a
`SinkingSound` and an empty `DieSound`. OpenYR follows the installed rules, so
the Destroyer sinks like the Aegis and the Dreadnought. The Sea
Scorpion (`Weight=2`) dies to its `DieSound`.

Such a ship does not explode. It keeps its picture, goes down 5 leptons a tick
and is gone at 400, as ModEnc says on `ShipSinkingWeight`, and leaves the
[wake](https://modenc.renegadeprojects.com/Wake) of a moving ship all the while
(#1899). What is under the surface is cut off at the water line, and the ship
loses its shadow at once. ModEnc adds that a ship the Giant Squid destroys
always sinks. OpenYR has no Squid yet.

Sinking is drawing only. The simulation drops the ship when it dies, so nothing
can aim at it and its cell is free. A save keeps the picture with the other
recent effects.

There is no guard order yet. The Dreadnought's `CanPassiveAquire=no` means it
fires only when told what to fire at, also on an attack move. Fire timing,
the spread of a volley, sinking and the choice of sounds have not been
compared with the original game.

## Diving submarines and the Dolphin (#1850)

New matches give every vehicle with `Underwater=yes` and `Cloakable=yes` a
dive. In the installed rules those are `SUB`, `BSUB`, `DLPH` and `SQD`, the
Giant Squid, which no side can build here yet. Older matches and saves keep
every boat in sight.

### Going down and coming up

`CloakingStages=` times the boat's `CloakingSpeed=` is the number of ticks a
boat takes to go down, and to come up again.
[CloakingStages](https://modenc.renegadeprojects.com/CloakingStages) counts
the steps and
[CloakingSpeed](https://modenc.renegadeprojects.com/CloakingSpeed) gives the
frames each one lasts. ModEnc says that -1 stages turn cloaking off. OpenYR
reads 0 the same way, and takes speeds above the 10 that ModEnc ends at.
[CloakDelay](https://modenc.renegadeprojects.com/CloakDelay) is the time in
minutes, 900 ticks each, that a boat stays up after it surfaces. A boat is out
of sight only when it is fully down, so it shows while it goes down and comes
up.

A boat goes down again `CloakDelay=` and one dive after it was last brought
up. Two things bring it up:

- Damage, from any source. Blasts and force-fire on the water above it reach
  it.
- A weapon of its own that does not have `DecloakToFire=no`. The boat comes up
  fully before it fires
  ([DecloakToFire](https://modenc.renegadeprojects.com/DecloakToFire)
  defaults to yes). The torpedoes and the sonic wave are `DecloakToFire=no`
  and leave the boat down. The Boomer's cruise missiles are not.

Standing still and ordinary sight, however close, change nothing. A boat that
has just arrived is up and goes down after the delay and one dive. One that is
not on water stays up.
[Underwater](https://modenc.renegadeprojects.com/Underwater) says so and calls
that effect untested.

The [Typhoon](https://cnc.fandom.com/wiki/Typhoon_attack_submarine) page and
the [GameFAQs
guide](https://gamefaqs.gamespot.com/pc/476890-command-and-conquer-red-alert-2-yuris-revenge/faqs/14539)
say that a Typhoon attacks without surfacing and shows when it is under
attack, which this follows. The same page says that a naval unit coming "too
close" surfaces it. The only closeness rule with a source is the sensor rule
below, and that is the one used.

### Who finds it

A boat is hidden from every house but its owner. A house finds it with a
vehicle or soldier of its own that has `SensorsSight=`, within that many cells
([SensorsSight](https://modenc.renegadeprojects.com/SensorsSight)), and loses
it when the detector leaves. Vehicles and soldiers with
[Sensors](https://modenc.renegadeprojects.com/Sensors)`=yes`, which soldiers
have unless the rules say otherwise, force an enemy boat in one of the eight
cells around them to the surface, where everybody sees it. Buildings find
nothing, the Psychic Sensor and `SensorArray=yes`
([SensorArray](https://modenc.renegadeprojects.com/SensorArray)) included:
ModEnc says that `SensorsSight=` has no effect on a building and that the
array logic is dead in Yuri's Revenge, and Project Perfect Mod
[posts](https://ppmforums.com/topic-27569/) agree. The GameFAQs guide says the
Psychic Sensor does find boats near water. Nothing in the air finds them. A
boat under mind control belongs to the house that holds it. The simulation has
no alliances, so no house shares what it finds.

[CloakStop](https://modenc.renegadeprojects.com/CloakStop) does nothing in
Yuri's Revenge. `Underwater=yes` also stops the sinking death and the wake.
[CloakSound](https://modenc.renegadeprojects.com/CloakSound) plays when a boat
begins to go down or to come up where the player is looking.

### What hiding does

Nobody who cannot see a boat can select it, order an attack on it or aim at it
on their own: not a unit, a passenger firing out of a transport, a building, a
garrison or the computer. Fragments of a split shot go after nothing that is
under water, found or not. An order on a boat that goes down, or that the
hunter's side loses, is dropped and the hunter stops where it is. An
attack-move then goes on to its destination, and a computer ship on a long
march goes on to the spot it was marching to. Rounds already in the air, a
dog's or drone's leap included, keep following it and hit. A boat that can be
seen but is still under water is safe from every weapon with
[NavalTargeting](https://modenc.renegadeprojects.com/NavalTargeting)`=0`,
which ModEnc gives as the value that cannot attack cloaked underwater things,
and buildings are all 0.

The player does not see a hidden boat on the battlefield or the radar, has no
cursor, health bar or muzzle flash for it and does not hear it fire. Its
torpedoes and waves show. A boat that a sensor has found shows on any ground
that is not black, also on a map with fog and beyond what the detector sees.
ModEnc's SensorsSight page says that it "will become visible and targetable".
The player's own boats, and boats a sensor has found, are drawn half
transparent while they are down. The computer follows the same rule for
targets. Its choice of which base defences to build still counts the money it
faces, hidden boats included.

### The Dolphin's wave

`SonicZap` has [IsSonic](https://modenc.renegadeprojects.com/IsSonic)`=yes`:
no shot, but a wave that lives 20 ticks and takes
[AmbientDamage](https://modenc.renegadeprojects.com/AmbientDamage) with its
warhead's `Verses=` from everything it has passed, on every one of those
ticks. The same page says that weapons with `IsSonic=yes` "do not deliver
conventional damage", so their `Damage=` does nothing. ModEnc gives a table of
how often a target is struck by when the wave reaches it, and the wave here
matches it. It covers 8 cells in its 20 ticks, which ModEnc's "not over 8
spaces" suggests but does not state. It hurts units and buildings within half
a cell of its line, friend and foe alike, except the shooter's own kind and
side when it is [TypeImmune](https://modenc.renegadeprojects.com/TypeImmune).
A shooter under mind control belongs to its new side, also while its wave is
on the way. The warhead's
[Sonic](https://modenc.renegadeprojects.com/Sonic)`=yes` throws a parasite off
what it strikes. An Iron Curtain or a Force Shield stops it.

### Not yet done

Nothing here has been compared with the original game. The ticks of a dive,
the circle a sensor covers, the speed and width of the wave, its drawing and
the half transparent boat are all choices. The Destroyer's Osprey, depth
charges, the Giant Squid, a radar event when a sensor finds a boat, and
`ProneDamage=` or walls under the wave are not modelled. Boris, the Mirage
Tank and the other things that hide on land stay out. A land unit with
`Cloakable=yes` would use the same dive timer and sensor pass, and the Mirage
Tank's disguise would need only the question of who can see a unit, with
`DetectDisguise=` for the detectors.

## C4 and Crazy Ivan (#1849)

`C4=yes` infantry mine buildings, a Crazy Ivan sticks bombs on whatever he
can reach, and an Engineer takes the bombs off when told to. Only matches that start with
this change have any of it. In an older match these weapons still only shoot.

### Keys

| Key | Where | Meaning |
| --- | --- | --- |
| `C4` | infantry | Plants a charge on a building |
| `CanC4` | building | `no` refuses a charge |
| `C4Delay`, `C4Warhead` | `[CombatDamage]` | Fuse in minutes and what it hits with |
| `Ivan` | infantry | Never aims at `Bombable=no`, whatever its weapon. The weapon decides who bombs |
| `IvanBomb` | warhead | The weapon sticks a bomb and does no damage |
| `BombDisarm` | warhead | The weapon removes a bomb and does no damage |
| `IvanTimedDelay`, `IvanDamage`, `IvanWarhead` | `[CombatDamage]` | Fuse in frames and the blast |
| `IvanIconFlickerRate` | `[CombatDamage]` | Frames between the two pictures of a pair |
| `CanDetonateTimeBomb`, `CanDetonateDeathBomb` | `[CombatDamage]` | Whether the player may set a bomb off |
| `Bombable` | type | `no` refuses a bomb |
| `BombSight` | type | Cells within which it sees the bombs of others |
| `AttackCursorOnFriendlies` | type | A plain click on its own side attacks |
| `BombTickingSound`, `BombAttachSound` | `[AudioVisual]` | Sounds of a bomb |

The installed rules, read on 2 January 2027, give a fuse of .03 minutes (27
frames) for a charge and 450 frames for a bomb, which does 450 damage with
`CellSpread=1.5`. `CanC4=no` is set on `CAMISC01`, `CAMISC02`, `CAMISC06` and
`AMMOCRAT`. No type sets `Bombable=no`. Both detonation flags are `no`.
OpenYR names none of these values or types in code.

### Charges

A SEAL, Tanya or Psi Commando ordered to attack a building walks to it, as an
Engineer does, lights the fuse and steps two cells away. The charge does the
`C4Warhead` share of the building's full strength, which is all of it with the
installed `Super`. A Force Shield stops the damage and the charge is still
spent. The kill counts for the planter. A building that refuses a charge is
shot instead.

[ModEnc C4](https://modenc.renegadeprojects.com/C4),
[CanC4](https://modenc.renegadeprojects.com/CanC4),
[C4Delay](https://modenc.renegadeprojects.com/C4Delay) and
[C4Warhead](https://modenc.renegadeprojects.com/C4Warhead) support the rules.
The [SovietRedNemesis guide](https://gamefaqs.gamespot.com/pc/914165-command-and-conquer-red-alert-2/faqs/9899)
says a SEAL or Tanya never picks a building by themselves, so OpenYR plants on
an order only.

### Bombs

A Crazy Ivan in reach of a unit or building sticks a bomb on it, friend or
foe, but never on himself, never a second one and never on `Bombable=no`.
When the fuse runs out, the carrier takes `IvanDamage` through `IvanWarhead`
and so does everything around it, including the side that planted it. A Force
Shield or the Iron Curtain keeps both off what it covers. An idle
Ivan bombs the enemies he picks like any soldier. A Crazy Ivan with
`Explodes=yes` and no `DeathWeapon` blows up when killed, with the `Damage` of
his weapon through `IvanWarhead`. A bombed Ivan who dies gives both blasts.

The picture over a carrier comes from `BOMBCURS.SHP` drawn with
`MOUSEPAL.PAL`. Its first twelve frames are six pairs, one for each sixth of
the fuse, as [ModEnc IvanIconFlickerRate](https://modenc.renegadeprojects.com/IvanIconFlickerRate)
describes. The planting side sees its bombs, and so does a side with a
`BombSight=` unit close enough. Nobody else does, and that includes the side
of the carrier. The [SovietRedNemesis guide to Yuri's Revenge](https://gamefaqs.gamespot.com/pc/476890-command-and-conquer-red-alert-2-yuris-revenge/faqs/14539)
says an Engineer detects bombs within 4 cells, and [players of a mod](https://forums.revora.net/topic/89031-beta-revision-2-proposed-changelog/page-21)
tested that a bomb stays invisible until an Engineer is close. Another
[guide](https://gamefaqs.gamespot.com/pc/476890-command-and-conquer-red-alert-2-yuris-revenge/faqs/18220)
says every player sees it. The attach sound and the ticking play only
for a bomb the player can see, and the blast only where the player has sight.

With `CanDetonateTimeBomb=yes` a double click on the carrier sets off the
player's own bomb. `CanDetonateDeathBomb=yes` does the same for a bomb on the
player's own object only.

[ModEnc Ivan](https://modenc.renegadeprojects.com/Ivan),
[IvanBomb](https://modenc.renegadeprojects.com/IvanBomb),
[IvanDamage](https://modenc.renegadeprojects.com/IvanDamage),
[IvanWarhead](https://modenc.renegadeprojects.com/IvanWarhead),
[IvanTimedDelay](https://modenc.renegadeprojects.com/IvanTimedDelay),
[Bombable](https://modenc.renegadeprojects.com/Bombable),
[CanDetonateTimeBomb](https://modenc.renegadeprojects.com/CanDetonateTimeBomb),
[CanDetonateDeathBomb](https://modenc.renegadeprojects.com/CanDetonateDeathBomb),
[BombTickingSound](https://modenc.renegadeprojects.com/BombTickingSound),
[BombAttachSound](https://modenc.renegadeprojects.com/BombAttachSound),
[AttackCursorOnFriendlies](https://modenc.renegadeprojects.com/AttackCursorOnFriendlies)
and [FireOnce](https://modenc.renegadeprojects.com/FireOnce) support the rules.
The [Crazy Ivan page](https://cnc.fandom.com/wiki/Crazy_Ivan) says a bomb goes
off when its carrier is destroyed, waits while the carrier is inside a
transport and that a dying Ivan explodes.

### Removing a bomb

An Engineer ordered onto a carrier whose bomb its side can see walks up and
removes it. The cursor is the disarm cursor of
[ModEnc BombDisarm](https://modenc.renegadeprojects.com/BombDisarm).

It never does so by itself. Both SovietRedNemesis guides say that an Engineer
defuses, "but not automatically", and
[ModEnc Engineer](https://modenc.renegadeprojects.com/Engineer) says that
`Engineer=yes` stops a unit from looking for targets.
[ModEnc BombSight](https://modenc.renegadeprojects.com/BombSight) says the
opposite, in words its older version credits to an INI guide.

### What OpenYR chose

Nothing public settles these points, so they are the simplest sensible
behaviour.

- A building holds one charge at a time. Selling it drops the charge, and a
  capture leaves it burning.
- A bomb whose carrier sits in a transport, a garrison or a Bio Reactor waits
  and goes off when the carrier comes out. When somebody dies inside, because
  there is no room to get out of the wreck, the bomb goes off there. The
  Crazy Ivan page says a bomb goes off when its carrier is destroyed. A guide
  to the first game says passengers do not, and its edition for Yuri's Revenge
  leaves that sentence out. A carrier that is ground up, consumed, sold or
  removed takes the bomb with it.
- A bomb stays on through deploying and packing up.
- A bomb stays with the side that planted it when its carrier or its planter
  changes sides. The kill counts for the planter.
- An Engineer cannot remove a bomb from itself.
- The bomb picture sits a little above the middle of its carrier.
- The friendly bomb cursor shows only when every selected unit is a bomber,
  and an order to enter something wins over it.

### Still missing

- Charges of Tanya and the SEAL on vehicles and ships, which `Sapper` fires
  (#1880).
- Charges and bombs on bridge huts (#1882), the Chrono Ivan and swimming.
- The skull in the last frame of `BOMBCURS.SHP`.
- Computers do not train a Crazy Ivan and never plant a charge. One that a
  map gives them picks targets like any soldier (#1889).
- The ticking keeps the direction it started with when its carrier moves.

None of this has been compared with a running copy of the original game.

```sh
cargo test -p yr-sim --lib demolition::
cargo test -p yr-app --lib bombs::
cargo test -p yr-app --bin openyr roster::charges
```

## Attack dogs and Terror Drones (#1852)

New matches at roster 7 add the dogs (`ADOG`, `DOG`, `YADOG`, `YDOG`) and the
Terror Drone (`DRON`). A weapon with `LimboLaunch=yes` whose warhead has
`Parasite=yes` takes its owner off the map when it fires. The shot is the
owner. It is drawn with the projectile's art, cannot be shot or ordered, and
is still counted as a unit of its side. Every number comes from the rules.

### What public sources settle

[ModEnc on Parasite](https://modenc.renegadeprojects.com/Parasite),
[ModEnc on LimboLaunch](https://modenc.renegadeprojects.com/LimboLaunch),
[ModEnc on Parasiteable](https://modenc.renegadeprojects.com/Parasiteable),
[ModEnc on SuppressionThreshold](https://modenc.renegadeprojects.com/SuppressionThreshold),
[ModEnc on Natural](https://modenc.renegadeprojects.com/Natural),
[ModEnc on Unnatural](https://modenc.renegadeprojects.com/Unnatural),
[ModEnc on NavalTargeting](https://modenc.renegadeprojects.com/NavalTargeting),
[ModEnc on Verses](https://modenc.renegadeprojects.com/Verses),
[ModEnc on NeverUse](https://modenc.renegadeprojects.com/NeverUse),
[ModEnc on GuardRange](https://modenc.renegadeprojects.com/GuardRange),
[ModEnc on DefaultToGuardArea](https://modenc.renegadeprojects.com/DefaultToGuardArea),
[ModEnc on ReselectIfLimboed](https://modenc.renegadeprojects.com/ReselectIfLimboed),
[ModEnc on UnitRepair](https://modenc.renegadeprojects.com/UnitRepair) and
[ModEnc on Rocker](https://modenc.renegadeprojects.com/Rocker) settle these
rules:

- A soldier dies at once, whatever its health. Buildings are never entered.
- Anything else holds the parasite, which cannot be targeted while inside. It
  bites with the weapon's `Damage` every `ROF` ticks, scaled by `Verses`.
- `Parasiteable=no` refuses every parasite. A warhead with 0% against an
  armour refuses the attack order, retaliation and acquisition alike.
- `Natural=yes` cannot attack anything `Unnatural=yes`, so a dog leaves a
  Brute alone although its plate armour takes full damage.
- `NavalTargeting=6` keeps dogs and drones from shooting into water.
- A host that the parasite's own bites destroy leaves it unhurt. A host that
  another weapon finishes within the suppression window takes it along. A
  blow of more than `SuppressionThreshold` opens a window of twice its damage
  less the threshold, in ticks. Both use the damage before armour and distance
  weaken it.
- A parasite that cannot go on water is lost when its host dies there.
- A repair depot (`UnitRepair=yes`) and a repair vehicle destroy it.
- The drone's `Rocker=yes` warhead tilts the vehicle on each bite.
- `DefaultToGuardArea=yes` looks 1.1 times as far as twice `GuardRange`,
  which is first held to 16 cells. Without `GuardRange` the longer of the two
  weapon ranges counts, so the never used `VirtualScanner` widens the search.
- A selected dog or drone is selected again when it comes out.

The wiki pages on the
[Terror Drone](https://cnc.fandom.com/wiki/Terror_Drone_(Red_Alert_2)) and the
[Attack Dog](https://cnc.fandom.com/wiki/Attack_dog_(Red_Alert_2)) add that a
vehicle holds one drone, that a grinder and the Iron Curtain destroy it, that
an infected construction vehicle cannot deploy, and that a dog whose prey dies
in mid air lands unharmed.

### OpenYR choices

- `Parasiteable` allows parasites unless it says `no`. ModEnc's table gives
  `no` as the default and its text says the installed game needs `yes`.
- The first bite lands as the drone gets in.
- A dog lands where its prey stood, or on the nearest free cell within two.
  If all of those are taken it shares one. A drone comes out the same way. It
  is ready to leap at once, and a dog waits out its reload.
- A dog or drone that is told to attack its own side does. `AffectsAllies`
  defaults to `yes`, and neither warhead sets it.
- A dog keeps an attack-move through its leap. Getting inside a vehicle ends
  the drone's.
- Idle dogs and drones keep their guard-area search and continue the chase.
  On attack-move in new matches, the range-only secondary is the cutoff
  for both acquiring and keeping a target (#1886).
- A host that changes sides keeps its parasite. A crushed host, or one that
  dies by firing, takes it along.
- A depot removes the parasite for nothing. New matches then repair the
  vehicle, as [service depots](#service-depots-and-shipyard-repairs-1885-1881)
  describe.
- The kill of a host is credited to the drone. Dogs and drones are
  `Trainable=no`, so neither gains a rank.
- The computer does not build dogs or drones, and does not drive an infested
  vehicle to a depot.

### Not yet done and not compared

Nothing here has been compared with a running copy of the original game. Range
is measured between unit positions, although the dog's weapon sets
`CellRangefinding=yes`. Bites make no sound and no sparks. Sonic damage does
not shake a parasite off. The Giant Squid (`ParasitePlus`, `Paralyzes`,
`Culling`), spies, tank bunkers and the Chrono Legionnaire are not built, and
neither is anything that teleports a vehicle.

## Walls (#1858)

New matches offer each side's buildable wall (`GAWALL` for Allies, `NAWALL`
for Soviets and `GAFWLL` for Yuri) under the Defences tab with no roster
number change. Older matches keep their building list, setup key, saves and
restarts unchanged.

### Rules and placement

In installed `RULESMD.INI`, `GAWALL`, `NAWALL` and `GAFWLL` set `Wall=yes`,
`Cost=100`, `Strength=300`, `Armor=concrete`, `BuildCat=Combat`,
`Adjacent=8`, `BaseNormal=no`, `GuardRange=5`, `Selectable=no`,
`Repairable=false` and `Explosion=TWLT070,S_BANG48,S_BRNL58,S_CLSN58,S_TUMU60`.
Allied and Soviet walls require `GAPILE` and `NAHAND` at `TechLevel=1`;
Yuri's Citadel Wall (`GAFWLL`) requires `YABRCK` at `TechLevel=2`. Global
`[General] WallBuildSpeedCoefficient=3.0` slows wall production by 3x
(`189` ticks at `Cost=100`, `BuildSpeed=0.7`).

Each wall's art sets `Foundation=1x1`, `ToOverlay=` (same name),
`DamageLevels=3` and `NewTheater=yes`. Placing a finished wall converts it
to an overlay entry in `Sim.walls` rather than a `Building`, matching
[ModEnc Wall](https://modenc.renegadeprojects.com/Wall) and
[ModEnc ToOverlay](https://modenc.renegadeprojects.com/ToOverlay). Because
it is an overlay with `BaseNormal=no`, `Selectable=no` and
`Repairable=false`, it does not extend buildable radius
([ModEnc BaseNormal](https://modenc.renegadeprojects.com/BaseNormal),
[ModEnc Adjacent](https://modenc.renegadeprojects.com/Adjacent)), shows no
owner remap colour (verified by zero remap indices `16..=31` across all 96
frames of `GTWALL.SHP`, `NTWALL.SHP`, `GGFWLL.SHP` and `GAFWLL.SHP` and
consistent with the remap note on ModEnc `Wall`), and cannot be selected,
sold, repaired or captured
([ModEnc Repairable](https://modenc.renegadeprojects.com/Repairable),
[C&C Wiki Fortress walls](https://cnc.fandom.com/wiki/Fortress_walls_(Red_Alert_2))).

When a wall is placed in a cardinal line with an existing wall of the same
overlay type within `GuardRange=` cells (up to 4 intermediate cells for
`GuardRange=5`), every unobstructed intermediate cell at the same height is
filled automatically for zero extra credits. An obstacle, height step, ramp,
overlay, building or ground unit in the gap stops the fill along that arm
without refusing a valid clicked anchor cell. The placement ghost highlights
all cells the line will occupy.
[ModEnc GuardRange](https://modenc.renegadeprojects.com/GuardRange) and
[ModEnc WallBuildSpeedCoefficient](https://modenc.renegadeprojects.com/WallBuildSpeedCoefficient)
describe both keys, and player guides confirm free 4-tile line fills.

### Connection mask, art and damage

Standing walls compute their 4-bit cardinal connection mask against
neighbours of the same overlay kind only: North (`y - 1`) = 1, East
(`x + 1`) = 2, South (`y + 1`) = 4 and West (`x - 1`) = 8, measured
empirically from `GTWALL.SHP` frames 0, 1, 2, 4 and 8. The joints in a map's
overlay data are worked out again from what stands beside each wall. All three retail wall
SHPs carry 96 frames: 48 body frames (`3` damage levels times `16` masks)
followed by 48 shadow frames (`frame + 48`), drawn with `UNIT*.PAL` and the
1x1 building anchor offset. `GAFWLL` ships only `GGFWLL.SHP` (`GENERMD.MIX`,
102x74) and `GAFWLL.SHP` (`SNOWMD.MIX`, 102x74) with no per-theater files,
so `NewTheater=yes` walls use the building theater-letter, generic `G`, then
plain filename fallback.

Three warhead flags hurt a wall, and the most inclusive one counts
([ModEnc Wall](https://modenc.renegadeprojects.com/Wall),
[ModEnc Wood](https://modenc.renegadeprojects.com/Wood),
[ModEnc WallAbsoluteDestroyer](https://modenc.renegadeprojects.com/WallAbsoluteDestroyer)).
`Wall=yes` does damage regardless of armour, `Wood=yes` only to walls with
`Armor=wood`, and `WallAbsoluteDestroyer=yes` destroys any wall at once. A
shot takes the printed `Damage=` of its weapon, so `Verses=` plays no part.
Blasts reach the walls around them and lose strength towards their edge as
they do for units. Death weapons, crashing planes and Crazy Ivan's bombs hurt
walls by the same rule. Units aim at a wall with the
[ground force-fire](#ground-force-fire-1867) of #1867.

`DamageLevels=` counts the states of a wall, the whole one included, and a
higher number makes the wall harder to destroy in proportion
([ModEnc DamageLevels](https://modenc.renegadeprojects.com/DamageLevels)).
OpenYR gives each level the full `Strength=`, so the installed walls stand
900 damage. A wall that loses a level deals 200 damage to the walls in the
four cells next to it, which ModEnc lists under `Wall`. Its page says that an
injured wall does so. OpenYR takes that to mean a lost level, and the
neighbours pass nothing on.

A damaged Allied or Soviet wall can be built over, which makes it whole for
the price of a new one. Yuri's wall cannot
([C&C Wiki](https://cnc.fandom.com/wiki/Fortress_walls_(Red_Alert_2))). No
rules key tells them apart, so the code names `GAWALL` and `NAWALL`. A unit
on the wall's cell prevents it, as it does for any building.

When a wall breaks it vanishes, leaves clear passable ground, plays its destruction effect and sound when visible, updates
neighbouring masks, and clears cached paths on moving ground units so routes
change mid-drive both when walls go up and when they come down.

The map's own walls stand before anything else does, so no starting unit is
put on one. A starting building takes the place of the walls under it. In
matches from before this change only walls with a telling name (`WALL`,
`FENCE`, `SAND`, `BARB` or `CYCL`) blocked the way, and units could start on
and drive through the others. Those matches keep that.

### Driving over fences and walls (#1792)

Four installed walls set `Crushable=yes`. They are the sandbags (`GASAND`)
and the black, white and prison camp fences (`CAFNCB`, `CAFNCW`, `CAFNCP`).
The Kremlin wall says no and the three that players build have no entry.
Every vehicle on the ground with `Crusher=yes` drives through the four and
flattens the piece under it. That covers the tanks, ore miners and
construction vehicles. Infantry and the IFV go around or stop.

ModEnc disagrees with itself on the Grizzly. Its page
[Who crushes whom](https://modenc.renegadeprojects.com/Who_crushes_whom) asks
for the two keys alone. [Crushable](https://modenc.renegadeprojects.com/Crushable)
adds a movement zone that lets the vehicle onto the object, and on
[MovementZone](https://modenc.renegadeprojects.com/MovementZone) only the
Battle Fortress's zone counts on walls. Players settle it. A
[modding guide](https://steamcommunity.com/sharedfiles/filedetails/?id=3522715777)
gives fences as what `Crusher=yes` flattens, one
[forum thread](https://bbs.ra2diy.com/forum.php?mod=viewthread&tid=11218)
complains that tanks drive straight through sandbags that stop infantry, and
[another](https://forums.cncnet.org/topic/9941-final-alert-2-help-sandbags/)
recommends `Crushable=no` against just that.

The Battle Fortress (`OmniCrusher=yes`) flattens every wall, concrete
included. The [C&C Wiki](https://cnc.fandom.com/wiki/Battle_Fortress) quotes
the official description, which has it crush walls as easily as infantry, and
a [players' guide](https://gamefaqs.gamespot.com/pc/476890-command-and-conquer-red-alert-2-yuris-revenge/faqs/18220)
agrees.

A route treats such a wall as the ground under it, at the same speed. The
piece falls on the tick that the centre of the hull enters its cell. It
plays its own `CrushSound` there and no explosion. The pieces beside it
close up, and any shot aimed at it is called off. Nobody plans a new route,
since none got longer. A new tank rolls over a fence right in front of the
factory door, while other vehicles wait inside for room. The rally point of a
War Factory may sit on a fence. A construction yard that packs up to move
plans its first route around fences.

Nothing here has been compared with the original. Walls have no owner in
OpenYR, so a Fortress also drives through those of its own side. Whether the
original tilts the hull or slows it down is not known.

### Walls stop shots (#1888)

New matches read `SubjectToWalls=` from each projectile in `RULESMD.INI` and
record the weapon source identities that carry it (`Sim::configure_wall_shots`).
Older saves omit this table and keep every shot, hash, byte and restart
unchanged.

Ten projectiles in installed `RULESMD.INI` set `SubjectToWalls=yes`:
`AAHeatSeeker3`, `ADOGJUMP`, `Cannon`, `DOGJUMP`, `FlakTProj`, `InvisibleLow`
(also spelled `Invisiblelow` on the Gattling ground weapons), `JUMP`, `SQDJUMP`,
`SmallCometP` and `SmallTeslaP`. Every other projectile either sets
`SubjectToWalls=no` or leaves it unset (the engine default is `no`), including
arcing artillery shells (`Ballistic`, `GrandCannonBall`, `Lobbed`, `Lobbed2`),
missiles (`HeatSeeker`, `AAHeatSeeker`, `AAHeatSeeker2`, `MedusaProjectile`,
`NavalToGroundSeeker`), prism beams (`LargeCometP`, `SuperCometP`) and garrison
weapons (`InvisibleHigh`). The flag is read for primary, secondary, elite,
IFV gunner, gattling stage, garrison and structure defence weapons.

A single integer DDA in `crates/yr-sim/src/walls/shots.rs` decides which map
cells a straight segment crosses using exact lepton arithmetic (256 leptons per
cell, `i128` cross-products, no floating point). Traversing from `B` to `A`
visits the exact reverse sequence of traversing from `A` to `B`. When a segment
passes through an exact grid corner, both orthogonal corner cells are visited
in reverse-symmetric order (`(cx, cy + sy)` then `(cx + sx, cy)`), matching
movement's no-corner-cutting rule so shots cannot slip through a diagonal seam
between two walls.

When a standing wall lies strictly between a ground shooter and a ground target
(the endpoint cells themselves are excluded so force-fire directly at a wall
cell keeps working):

- A weapon whose warhead cannot hurt the wall (`Wall=no`, or `Wood=yes` alone
  against concrete) cannot fire through it. Automatic targeting (idle units,
  attack-move, structures, garrisons and computer teams) skips walled-off
  targets. On an explicit attack or ground-fire order, a mobile ground unit
  looks for the closest reachable passable cell in weapon range with a clear
  line to the target, using the cached connected-component labels and a bounded
  derived per-component firing-stand cache (capped at 256 LRU entries) that
  clears whenever a wall or building changes. It keeps a valid planned stand
  across ticks to avoid oscillation and per-tick map searches.
- A weapon whose warhead can hurt the wall (`Wall=yes`,
  `WallAbsoluteDestroyer=yes`, or `Wood=yes` against wooden walls) may aim over
  the wall. If the projectile is instant and invisible (`Inviso=yes`, zero
  speed, such as the Tesla Tank's `TankBolt`), the shot passes the wall and
  reaches the target (including a second wall behind the first). If the
  projectile moves (`Inviso=no`, positive speed, such as tank `Cannon` shells),
  it flies toward the target and hits the first standing wall it crosses, once,
  at that wall's centre with its blast if any, and ends there. When a moving
  shell breaks a wall, a following shell crossing that cell on the same tick
  flies through the breach.
- A wall built or destroyed while a moving projectile is in flight takes effect
  on the next step.
- Attack Dogs (`DOGJUMP`, `ADOGJUMP`) and Terror Drones (`JUMP`) set
  `SubjectToWalls=yes` with `Wall=no`. They ignore targets behind walls when
  idle, route around walls on explicit orders, and if a wall is built in front
  of a leap already in flight, the leap aborts and lands the hunter on the near
  side of the wall so it never hangs in the air. An explicit attack order
  survives that abort while the prey is still valid so the hunter routes around
  the wall; a self-chosen target is dropped.

### What OpenYR chose

- Damage below a full level adds up from shot to shot. ModEnc does not say
  whether the original keeps it.
- Placed walls do not add a fog-of-war sight source (map walls have no owner
  and player-placed walls convert to neutral overlays).
- Placement plays `[AudioVisual] BuildingSlam` once per tick (not once per
  auto-filled cell) when the placed cell is in sight, and destruction plays
  `DieSound` or `[AudioVisual] BuildingDieSound` plus `Explosion=` when the
  broken cell is in sight.
- Exact grid corners include both orthogonal neighbour cells in reverse-symmetric
  order so diagonally touching walls do not leak shots between them.
- Warheads with `Wood=yes` and `Wall=no` (such as `Shock` on the Tesla Trooper)
  are allowed to aim over wooden walls (`Armor=wood`) and blocked by concrete
  walls (`Armor=concrete`), matching `WallHit::hurts_armor`.
- An intercepted moving projectile detonates at the centre of the first wall
  cell it enters so narrow blasts (such as `AP` with `CellSpread=.3`) always
  apply full printed damage to that wall and align the impact animation and
  sound with the wall cell.
- A mobile unit explicitly ordered to attack a completely walled-in target
  clears its movement target and rechecks the firing-stand cache every ten
  ticks (`BLOCKED_REPLAN_TICKS`) without running A* path searches or rescanning
  the grid while walls stay unchanged; attack-move drops a wall-blocked target
  and resumes its destination.
- Structures, garrisons and deployed infantry cannot walk, so when an ordered
  target ends up behind a wall they give up the order (as they do today when a
  target leaves their range) rather than holding the order while waiting. No
  public source settles this.
- A line-of-sight check to a building goes to its middle (`b.centre()`),
  matching where the shot aims and from where its range is measured. No public
  source settles this.
- Units in the air shoot and are shot at over walls without line blocking or
  wall interception. A plane on its dock stands on the ground, so a wall covers
  it. No public source settles this.

### Still missing

- `SubjectToCliffs=`, `SubjectToElevation=` and `Level=` projectile rules.
- Gates.
- Computer opponents planning or placing walls (`ConcreteWalls`, `AIBuildsWalls`) (#1889).
- Side-by-side comparison with a running copy of the original game.

```sh
cargo test -p yr-rules --lib subject_to_walls_parses_as_written
cargo test -p yr-sim --lib walls::tests
cargo test -p yr-render --lib wall_shp_candidates
cargo test -p yr-app --lib restarting_keeps_the_saved_walls
cargo test -p yr-app --lib restarting_keeps_the_saved_wall_shots
cargo test -p yr-app --lib an_older_match_still_draws_the_walls_of_its_map
cargo test -p yr-app --bin openyr roster::walls
```

## Airfields, Harriers and Black Eagles (#1851)

New matches at roster 8 append the two fixed-wing pad aircraft (`ORCA` and
`BEAG`) after the dogs and the Terror Drone of roster 7 and promote `Factory=AircraftType`
structures (`GAAIRC` and `AMRADR`) to `Role::Airfield`. Earlier rosters keep
`GAAIRC` and `AMRADR` as `Role::Combat` and omit `ORCA` and `BEAG`, preserving
their slot indices, setup fingerprints, save bytes and state hashes.

### Helipads, docks and production (`Factory=`, `Helipad=`, `UnitReload=`, `NumberOfDocks=`, `Dock=`, `DockingOffsetN=`, `PadAircraft=`, `SeparateAircraft=`)

[ModEnc on Factory](https://modenc.renegadeprojects.com/Factory),
[ModEnc on Helipad](https://modenc.renegadeprojects.com/Helipad),
[ModEnc on NumberOfDocks](https://modenc.renegadeprojects.com/NumberOfDocks),
[ModEnc on Dock](https://modenc.renegadeprojects.com/Dock),
[ModEnc on UnitReload](https://modenc.renegadeprojects.com/UnitReload),
[ModEnc on PadAircraft](https://modenc.renegadeprojects.com/PadAircraft) and
[ModEnc on SeparateAircraft](https://modenc.renegadeprojects.com/SeparateAircraft)
settle these rules:

- `Factory=AircraftType` hosts the `Factory::Aircraft` queue on
  `Role::Airfield` (`GAAIRC` with `ForbiddenHouses=Americans`, `AMRADR` with
  `RequiredHouses=Americans`). Airfields do not accept rally points.
- `Helipad=yes` and `NumberOfDocks=4` (clamped to 1 through 64) give each
  airfield four parking slots whose lepton offsets from the building centre
  come from `DockingOffset0` through `DockingOffset3` in `ARTMD.INI`
  (`0,-128,0`, `0,128,0`, `256,-128,0`, `256,128,0` on `[GAAIRC]`, clamped to
  `+-32768` leptons). Missing offsets fall back to `(0, 0)`.
- `ORCA` (`ForbiddenHouses=Alliance`) and `BEAG` (`RequiredHouses=Alliance`)
  both require `Prerequisite=RADAR` (satisfied by `GAAIRC` or `AMRADR`) and
  list `Dock=GAAIRC,AMRADR`. A completed aircraft spawns docked onto the
  lowest free slot of the primary airfield or another owned matching pad.
  Feng Rao's guide states that a Harrier can only be built if there is a space
  left for it to land, and Varkovsky's guide notes there can only be four of
  them at a time per airfield. Each airport-bound aircraft keeps a reserved
  `(pad, slot)` home while airborne, and queued `Factory::Aircraft` orders
  count against free docks. When every dock is occupied or queued, the
  sidebar cameo darkens like a missing prerequisite and new orders are
  refused without starting or debiting credits. If a dock is lost while an
  aircraft order is partway through building, that order pauses without
  advancing or charging credits until a dock frees.
- `FactoryPlant` `AircraftCostBonus` discounts `Factory::Aircraft` orders
  once per owner without stacking, matching `UnitsCostBonus`. On retail rules
  `NAINDP` sets `AircraftCostBonus=1`, so the discount only takes effect on
  authored or modified rules with a bonus other than 1.

### Flight, ammunition, reload, repair and targeting (`AirportBound=`, `Fighter=`, `Landable=`, `ROT=`, `Ammo=`, `InitialAmmo=`, `ManualReload=`, `ReloadRate=`, `RepairStep=`, `RepairRate=`, `FlightLevel=`, `PreventAttackMove=`, `CanPassiveAquire=`, `PipScale=`)

[ModEnc on AirportBound](https://modenc.renegadeprojects.com/AirportBound),
[ModEnc on Fighter](https://modenc.renegadeprojects.com/Fighter),
[ModEnc on Landable](https://modenc.renegadeprojects.com/Landable),
[ModEnc on ROT](https://modenc.renegadeprojects.com/ROT),
[ModEnc on Ammo](https://modenc.renegadeprojects.com/Ammo),
[ModEnc on InitialAmmo](https://modenc.renegadeprojects.com/InitialAmmo),
[ModEnc on ManualReload](https://modenc.renegadeprojects.com/ManualReload),
[ModEnc on ReloadRate](https://modenc.renegadeprojects.com/ReloadRate),
[ModEnc on FlightLevel](https://modenc.renegadeprojects.com/FlightLevel),
[ModEnc on PreventAttackMove](https://modenc.renegadeprojects.com/PreventAttackMove),
[ModEnc on CanPassiveAquire](https://modenc.renegadeprojects.com/CanPassiveAquire),
[ModEnc on PipScale](https://modenc.renegadeprojects.com/PipScale),
the [SovietRedNemesis guide to Yuri's Revenge](https://gamefaqs.gamespot.com/pc/476890-command-and-conquer-red-alert-2-yuris-revenge/faqs/14539),
Feng Rao's player guide and the CnCNet forum thread on Service Depot aircraft
repair settle these rules:

- `Ammo=1` and `InitialAmmo=-1` (full magazine on spawn) give `ORCA` and
  `BEAG` one missile per sortie. Firing a shot spends one round. `Ammo=-1`
  means unlimited, and OpenYR reads 0 and other negative values, which the
  page does not allow, the same way. Any other `InitialAmmo` is one less than
  what the plane starts with, and anything below -1 is an empty magazine.
  `Fighter=yes` skips the check that the aircraft faces its target.
  Non-fighters (`Fighter=no`) wait until their heading is within firing
  tolerance before shooting. That a fighter reloads at once while rounds
  remain, and flies on over the target after its last one before it curves
  home, is an OpenYR choice.
- Aircraft default to manual reload (`ManualReload` defaults to `true` on
  `AircraftTypes`). Per the SovietRedNemesis and Feng Rao guides, a damaged
  aircraft docked on a `UnitReload=yes` pad repairs automatically before
  reloading begins. Because a CnCNet thread notes that a Service Depot heals
  a plane much faster than an airfield dock (`RepairStep=8`, `URepairRate=.016`),
  OpenYR repairs docked aircraft for free by `[General] RepairStep` every
  `4 * RepairRate` (58 ticks for `.016`, unmeasured). ModEnc on `UnitReload`
  says that `RepairPercent`, which is a price, belongs to it, but the guides
  name none. Repair comes before the
  `ReloadRate` countdown (`[General] ReloadRate=.3` equals 270 ticks at 15
  ticks per second per round).
- `[General] FlightLevel=1500` (overridable per techno) sets cruise altitude
  in leptons. Takeoff climbs vertically from 0 to `FlightLevel`; landing
  descends vertically back to 0 over the dock point. Airborne fixed-wing
  aircraft never stand still and turn by `ROT=` in 1/256 of a circle per tick
  (3 for `ORCA` and `BEAG`) while advancing at `(stored * 4 + 12) / 25` leptons/tick (57
  leptons/tick for `Speed=14`, matching the calibrated vehicle timing scale).
  Armed circling orbits clockwise at the speed/ROT turning radius
  `R = (step * 41 / rot).max(256)` (~779 leptons, 3.0 cells for `ORCA`).
  Per Feng Rao's guide, empty jets ordered to Move over a point stay airborne
  only while the player keeps clicking Move and otherwise return home once
  they reach the point. On `Returning`, if the dock lies inside the turning
  circle (`d < 2 * (R + 128) * sin(|heading_error|)`), the plane holds a
  straight teardrop leg until clear, then curves onto final and settles onto
  the exact dock point when within one flight step (`<= step.max(96)` leptons
  and heading error `<= 48/256`) to start vertical landing descent.
- `PreventAttackMove=yes` causes `Command::AttackMove` to skip the aircraft
  alone and in mixed selections. `CanPassiveAquire=no` prevents idle target
  acquisition. Clicking an owned matching airfield with a `Landable=yes`
  airborne aircraft orders `Command::EnterBuilding` with the Enter cursor.
- `PipScale=Ammo` draws one filled mark per round when `PipWrap=0` (per
  [ModEnc on PipScale](https://modenc.renegadeprojects.com/PipScale) and
  [ModEnc on PipWrap](https://modenc.renegadeprojects.com/PipWrap), Red Alert 2
  draws one pip per round rather than Tiberian Sun's groups of five) and draws
  nothing for empty ammo pips.
- Per the SovietRedNemesis guide (a Terror Drone attacks aircraft when they
  are on land and damages them like land units), a parked aircraft docked at
  altitude 0 is a ground target (`!Unit::is_airborne()`) for `TargetRules`,
  `NavalRules`, ground blasts, garrison fire, split fire, guard acquisition
  and Crazy Ivan bombs, and cannot be targeted by `AA`-only weapons. From the
  tick it lifts off until the tick it docks again, it is an air target. On
  takeoff or touchdown, incompatible unit/defence attack orders and pending
  bursts drop. A Crazy Ivan bomb planted on a parked plane flies with it in
  the sky, emits `Event::BombExploded` with the aircraft's flight altitude if
  it detonates mid-air (and altitude 0 on the ground), and detonates at ground
  impact if the plane crashes. Weapon range stays horizontal 2D, which is an
  OpenYR choice pending original-game comparison.
- A Terror Drone that climbs into a parked plane bites on during the flight
  and is lost with the plane when it is shot or bitten down in the air. The
  guide says that drones attack parked planes. What happens to one in the
  air is an OpenYR choice.
- A plane with a missile takes an order on bare ground
  ([ground force-fire](#ground-force-fire-1867)). It takes off, fires once at
  the point and comes home. An empty plane refuses the order.

### Pad loss, capture, crashes, sky art and audio (`Explodes=`, `DeathWeapon=`, `DeathWeaponDamageModifier=`, `AuxSound1=`, `AuxSound2=`, `VoiceCrashing=`, `CrashingSound=`, `ImpactLandSound=`)

[ModEnc on Explodes](https://modenc.renegadeprojects.com/Explodes),
[ModEnc on DeathWeapon](https://modenc.renegadeprojects.com/DeathWeapon),
[ModEnc on DeathWeaponDamageModifier](https://modenc.renegadeprojects.com/DeathWeaponDamageModifier),
[ModEnc on AuxSound1](https://modenc.renegadeprojects.com/AuxSound1),
[ModEnc on AuxSound2](https://modenc.renegadeprojects.com/AuxSound2),
[ModEnc on VoiceCrashing](https://modenc.renegadeprojects.com/VoiceCrashing),
[ModEnc on CrashingSound](https://modenc.renegadeprojects.com/CrashingSound),
[ModEnc on ImpactLandSound](https://modenc.renegadeprojects.com/ImpactLandSound)
and the `cnc.fandom.com` pages on Airforce Command Headquarters and the
Harrier settle these rules:

- Capturing an airfield with an engineer, mind-controlling it, or releasing it
  from mind control transfers its parked aircraft to the new owner (clearing
  orders, bursts, mind links and AI tracking while preserving rank, health,
  ammo and dock timers); airborne aircraft belonging to that airfield remain
  with the previous owner. When a parked aircraft leaves the player's side
  with its airfield (on capture, mind control, or release), it leaves the
  player's selection and any control group. When a parked aircraft itself
  changes sides separately from its airfield, it takes off and flies straight
  to a free dock of its new side, or crashes/dies if its new side has no free
  dock.
- OpenYR distinguishes airport-bound aircraft from map-placed aircraft spawned
  without an airfield via the persisted `Flight::pad_bound` flag. Aircraft
  built onto a pad, map-placed aircraft that start on or claim a free dock at
  map load, and aircraft manually ordered to land at a pad have
  `pad_bound = true`; map-placed aircraft spawned when no free matching dock
  exists have `pad_bound = false`, stay circling without crashing, and never
  auto-claim a dock unless ordered to land.
- Destroying an airfield destroys aircraft docked on it. Selling an airfield
  moves each parked aircraft only to an airfield with a free dock (in
  ascending unit ID order); any `AirportBound=yes`, `pad_bound=true` aircraft
  without a free dock dies on the ground instead of circling over a full pad.
  Per [ModEnc on AirportBound](https://modenc.renegadeprojects.com/AirportBound)
  and the C&C Wiki pages on the
  [Harrier](https://cnc.fandom.com/wiki/Harrier) and
  [Airforce Command Headquarters](https://cnc.fandom.com/wiki/Airforce_Command_Headquarters),
  when an `AirportBound=yes`, `pad_bound=true` aircraft has no valid reserved
  dock and no free dock exists on any owned matching airfield (whether every
  airfield is gone or every surviving airfield is full), an idle (`Circling`),
  `Returning`, or `Landing` plane crashes at once, while a plane with an active
  order (`Attack`, `AttackGround`, or `Move`) finishes its order and crashes
  when done. When multiple homeless planes compete for one free dock, the
  plane with the lower unit ID claims it. A plane whose own reserved dock
  survives on a full airfield keeps its pad and does not crash.
- An airborne aircraft reduced to 0 HP enters `Falling` instead of vanishing
  in place. It keeps `hp == 0`, drops all attackers, curves by `ROT` each
  tick when `Fighter=yes`, draws on every descending tick, and is unselectable
  while falling. Projectiles already in the air (flak, homing missiles and
  shells) keep tracking the falling plane and detonate on arrival, while no
  new attack order or shot may start against a falling plane. At altitude 0 it
  emits `FatalHit`, `AirCrashed` and `Died`, credits its stored killer,
  detonates any Crazy Ivan bomb, and per ModEnc `Explodes` fires its crash
  weapon (`DeathWeapon` if set, otherwise its current primary weapon) onto
  ground targets (`target = 0`). `DeathWeaponDamageModifier` scales it. ModEnc
  says so for a `DeathWeapon` only, and no installed type has the one without
  the other. A wall in the cell takes the full damage wherever in the cell
  the plane comes down.
  Aircraft destroyed while parked on a pad or with a lost airfield use
  ordinary death explosions and do not fire the crash weapon.
- Shooter and target flight altitude lift muzzle flashes, beams, shells, line
  trails, projectile trailers, hit/flak bursts and Crazy Ivan bomb icons on
  the tick each shot fires or hits, tracking targets that move, land or fall
  and restoring the same positions across mid-flight saves. Crash destruction
  art spawns at the exact `AirCrashed` impact coordinates live and on reload.
- Takeoff plays `AuxSound1`, landing plays `AuxSound2`, crash start plays
  `VoiceCrashing` (for the local player) and `CrashingSound`, and ground
  impact plays `ImpactLandSound`, all read from the type's rules and gated on
  local sight or ownership.
- Turned down from review and left out: `CurrentStrengthDamage` and
  `FallingDamageMultiplier` apply to Magnetron lifted and dropped units
  rather than crashing aircraft; dock offsets outside a building's foundation
  do not occur in the installed rules.
- Vertical climb (`100` leptons/tick), landing descent (`100` leptons/tick),
  crash descent (`75` leptons/tick), dock repair period (`4 * RepairRate` =
  58 ticks, free), fixed-wing flight speed (`(stored * 4 + 12) / 25` = 57
  leptons/tick for `Speed=14`), vector-field orbit and teardrop final
  approach are OpenYR choices not yet compared against the original game. So
  are the unit of `ROT` and the clockwise circle, docks at `(0, 0)` where art
  gives no offset, the lowest free place for a new plane, waiting orders that
  stop without charging while a place is lost, and who gets which place when
  an airfield is sold, lost or changes sides.
  A computer neither builds planes nor sends the ones it has to attack
  (#1889). Rocketeers (`JUMPJET`) and other jumpjets remain later slices.

## Radiation and the Desolator (#1853)

New matches enable ground radiation fields, repeating `AreaFire` deployment,
`ImmuneToRadiation` checks, and unconditional `SelfHealing=yes` (#1799).
Roster 10 appends Iraq's Desolator (`DESO`) after roster 9 so earlier rosters,
saves and restarts keep their previous slots, bytes, state hashes and events.

### Sources

Public references consulted alongside the installed `rulesmd.ini` and
`artmd.ini` (read on 2 January 2027):

- [ModEnc on Radiation](https://modenc.renegadeprojects.com/Radiation),
  [RadLevel](https://modenc.renegadeprojects.com/RadLevel),
  [RadDurationMultiple](https://modenc.renegadeprojects.com/RadDurationMultiple),
  [RadApplicationDelay](https://modenc.renegadeprojects.com/RadApplicationDelay),
  [RadLevelMax](https://modenc.renegadeprojects.com/RadLevelMax),
  [RadLevelDelay](https://modenc.renegadeprojects.com/RadLevelDelay),
  [RadLightDelay](https://modenc.renegadeprojects.com/RadLightDelay),
  [RadLevelFactor](https://modenc.renegadeprojects.com/RadLevelFactor),
  [RadLightFactor](https://modenc.renegadeprojects.com/RadLightFactor),
  [RadTintFactor](https://modenc.renegadeprojects.com/RadTintFactor),
  [RadColor](https://modenc.renegadeprojects.com/RadColor),
  [RadSiteWarhead](https://modenc.renegadeprojects.com/RadSiteWarhead),
  [ImmuneToRadiation](https://modenc.renegadeprojects.com/ImmuneToRadiation),
  [IsRadBeam](https://modenc.renegadeprojects.com/IsRadBeam),
  [Deployer](https://modenc.renegadeprojects.com/Deployer),
  [DeployFire](https://modenc.renegadeprojects.com/DeployFire),
  [AreaFire](https://modenc.renegadeprojects.com/AreaFire),
  [FireOnce](https://modenc.renegadeprojects.com/FireOnce),
  [Fearless](https://modenc.renegadeprojects.com/Fearless),
  [SelfHealing](https://modenc.renegadeprojects.com/SelfHealing),
  [CellInset](https://modenc.renegadeprojects.com/CellInset). The live host
  first answered with HTTP 502, so archived copies were read, and the pages
  on `AreaFire`, `SelfHealing`, `RadTintFactor`, `RadColor` and
  `ImmuneToRadiation` were read again on the live site.
- Second-source guides cross-checked against ModEnc: C&C Wiki pages on the
  [Desolator](https://cnc.fandom.com/wiki/Desolator_(Red_Alert_2)) and
  [Demolition Truck](https://cnc.fandom.com/wiki/Demolition_truck_(Red_Alert_2)),
  and the Project Perfect Modding
  [radiation rules overview](https://www.ppmsite.com/forum/viewtopic.php?t=29563).

### `[Radiation]` parameters, overlap and decay

Any weapon carrying a positive `RadLevel=` (`RadEruptionWeapon`, `Demobomb`,
`NukePayload`, `CRNuke` in the installed rules) creates or refreshes a
radiation site centred on the impact cell when it fires, hits via a moving
projectile, or detonates as a `DeathWeapon` (`Explodes=yes`). Radius comes
from the weapon warhead's `CellSpread=`.

- Lifetime is `RadLevel * RadDurationMultiple` ticks. Every `RadLevelDelay`
  ticks the site's active `level` steps down in a staircase from remaining
  lifetime (`ceil(remaining / RadDurationMultiple)`). Every `RadLightDelay`
  ticks the visible `light_level` catches up to `level`, so the ground glow
  fades on its own visual cadence.
- Every `RadApplicationDelay` ticks, each eligible unit standing on an
  irradiated cell takes `floor(effective_level * RadLevelFactor * verse)`
  damage using `[Radiation] RadSiteWarhead=` (`RadSite` in installed rules),
  where `effective_level = min(sum_of_sites_at_cell, RadLevelMax)`.
- Distinct sites stand beside each other, sum in cells where they overlap,
  cap effective damage and glow at `RadLevelMax`, and decay independently on
  their own timers. A second hit at the exact same `(cell, spread)` merges
  into that site. Their levels add up to `RadLevelMax`, and a site that is
  stronger than that already keeps its level and its lifetime.

### Target matrix, immunity and kill credit

- Ground infantry, vehicles, ships and docked pad aircraft standing on the
  ground take radiation site damage according to `RadSiteWarhead` `Verses=`.
- Buildings, airborne aircraft, passengers inside transports, soldiers inside
  garrisoned buildings, Iron Curtain units and types with
  `ImmuneToRadiation=yes` take 0 damage from radiation sites.
- Warheads with `Radiation=yes` (`RadBeamWarhead`, `RadEruptionWarhead` and
  `RadSite` in the installed rules) deal 0 damage to units and buildings with
  `ImmuneToRadiation=yes`. Their weapons can still target and fire at them,
  as ModEnc describes.
- Radiation sites hold no owner or shooter (`ShotOrigin.shooter = 0`). Kills
  from radiation sites grant no kill credit and no veterancy or ranks, and
  still carry `RadSiteWarhead`'s synthetic source identity so human infantry
  deaths play `InfDeath=7` (`NUKEDIE`).

### Desolator (`DESO`), repeating deployment and `SelfHealing=yes` (#1799)

- `DESO` fires `RadBeamWeapon` (and `RadBeamWeaponE` when elite) with
  `IsRadBeam=yes` sine-wave beams and `InfDeath=7` melt deaths, and boards
  the Allied IFV (`FV`) with `IFVMode=9` (`Weapon10=CRRadBeamWeapon`,
  `RadCannonTurretIndex=3` / `FVTUR3`).
- `DESO` sets `Deployer=yes`, `DeployFire=yes`, `Secondary=RadEruptionWeapon`
  with `AreaFire=yes` and `FireOnce=no`. Deploying plays `DesoSequence`
  `Deploy` (15 frames), then pulses `RadEruptionWeapon` every `ROF=60` ticks
  playing `DeployedFire` (7 frames) and `DesolatorDeploy` while holding
  `Deployed` between pulses until ordered to undeploy (`Undeploy`, 1 frame).
  Weapons with `AreaFire=yes` and `FireOnce=yes` pulse once and auto-pack
  after `UndeployDelay`.
- Each pulse also sets off the weapon's warhead in the soldier's own cell, as
  ModEnc describes for `AreaFire`. `RadEruptionWeapon` has `Damage=1`, and
  `RadEruptionWarhead` has `CellSpread=10` without `PercentAtMax`, so the
  blast takes one hit point from what stands beside the Desolator and
  rounds to nothing farther out. The radiation does the work.
- `SelfHealing=yes` (#1799) heals units on the field and buildings by 1 HP
  every `RepairRate` minutes (15 ticks in installed rules) regardless of
  rank, sharing the same field clock as elite `SELF_HEAL` so elites never
  double-heal. Consistent with existing rank healing, units inside
  transports or garrisoned buildings do not heal until they return to the
  field. ModEnc says `SelfHealing=yes` heals to full strength in Yuri's
  Revenge while the `rulesmd.ini` comment says half strength. OpenYR follows
  ModEnc and elite `SELF_HEAL` (up to full health).
- `Fearless=yes` is parsed in `yr-rules`; infantry fear and prone crawling
  are not simulated yet, so `DESO` never goes prone. `Crushable=no` and
  `ImmuneToPsionics=no` follow the existing crushing and mind-control tables.
- `CellInset=` on `RadEruptionWarhead` is parsed in `yr-rules` and unused,
  matching ModEnc's note that stock Yuri's Revenge does not use it.

### Ground glow rendering

Irradiated visible cells are rasterised over terrain diamonds before rubble,
shadows, objects and shroud edges in `crates/yr-app/src/radiation.rs`. Cells
from overlapping sites are summed before clamping to `RadLevelMax`, tinted by
`RadColor` (inverted when `RadTintFactor < 0`), brightened by
`RadLightFactor`, adjusted by map lighting, and clipped to player sight, the
shroud mask and the playfield width left of the sidebar. The height of each
of the four corners of a cell is read just inside that cell. The glow lies on
slopes, level neighbours touch with no gaps or double-blended seams, and the
glow of a cell on top of a cliff does not hang down over its edge.

### Clean-room choices and original-game gaps

None of these interactions have been compared with a running copy of the
original game. The following details are clean-room choices pending
original-game measurement:

- Spatial falloff across `CellSpread` uses linear integer fixed-point decay
  `level * (span - dist) / span` where `span = spread_leptons + 256` and
  `dist = isqrt(dx^2 + dy^2)` for `dist <= spread_leptons`.
- Same-cell, same-spread merging refreshes `remaining`, `level_timer` and
  `light_timer` and stops adding at `RadLevelMax`. No source says how the
  pulses of one Desolator add up. Without the limit each of them would
  lengthen the site by 500 ticks, and the ground would stay deadly for hours
  after the soldier packed up. A test on the original can settle it by timing
  how long the glow lasts after ten pulses.
- The global `next_apply` cadence starts at `RadApplicationDelay` ticks when
  the first radiation site appears (first tick of damage arrives after
  `RadApplicationDelay` ticks, preventing same-tick double damage with a
  Demolition Truck detonation).
- Ground glow tint and brightness formulas
  (`tint = clamp(intensity * |RadTintFactor| * 0.5, 0, 0.85)` and
  `bright = clamp(1 + intensity * RadLightFactor, 0.25, 2.0)`) are uncalibrated.
- Docked aircraft standing on an airfield pad take radiation damage; whether
  the original game damages docked planes and whether `SelfHealing=yes`
  heals units inside transports or garrisons or stops at half health remain
  to be measured against the original game.
- Nuclear missile superweapon launch and flight (`NukePayload`) remain a
  later slice, though `yr-sim` already creates radiation on projectile impact
  for any weapon carrying `RadLevel`.
- Computer opponents do not train or deploy the Desolator (#1889).

## Open-topped transports and the Battle Fortress (#1856)

`BFRT` (the Allied Battle Fortress) carries `OpenTopped=yes`, `Passengers=5`,
`SizeLimit=2`, `Size=6`, `Primary=20mmRapid`, `Strength=600`, `Armor=heavy`,
`TechLevel=10`, `Cost=2000`, `Prerequisite=GAWEAP,GATECH`, `OmniCrusher=yes`
and `IsSelectableCombatant=yes`, owned by the five Allied countries. Its
`EnterTransportSound` and `LeaveTransportSound` live in `[BFRT]`.

- `[CombatDamage]` provides `OpenToppedRangeBonus=2`,
  `OpenToppedDamageMultiplier=1.2` and `OpenToppedWarpDistance=7`. The warp
  override applies to the Chrono Legionnaire, who does not exist yet; it is
  parsed and stored without runtime behaviour.
- `OpenTransportWeapon` on infantry defaults to `-1` (choose normally from
  ground and air weapons). `0` locks the primary weapon (`GHOST`, `TANY`,
  `CCOMAND`, `BORIS`) and `1` locks the secondary weapon (`E1`, `GGI`,
  `YURIPR`).
- Weapons with `FireInTransport=no` stay silent inside an open-topped carrier
  (`TerrorBomb`, `DroneJump`, `BadTeeth`, `GoodTeeth`, `Punch`, `Smash`,
  `Mummypunch`, `DefuseKit`, `IvanBomber`, `MakeupKit`, `PunchE`, `SmashE`,
  `IvanBomberE`). Non-combat, suicide, bomb-planting, bomb-disarming,
  healing and parasite weapons cannot fire from inside either.
- Each passenger fires with its own weapon, rank, elite weapon overrides,
  `Burst`, `MinimumRange`, target rules (`AA`/`AG`), wall line-of-sight
  (#1888) and independent cooldown. Passenger cooldowns tick while riding and
  persist on exit. The rest of a burst is lost when its target is gone or the
  passenger leaves.
- A kill from inside counts for the carrier. The
  [Ares documentation](https://ares-developers.github.io/Ares-docs/new/customizableveterancy.html)
  says so of the unmodified game, and that the passenger learns instead when
  the carrier has `Trainable=no`. What an elite carrier can no longer use is
  lost.

Several open-topped behaviours are OpenYR choices not yet compared with the
original game.

- Shots from passengers originate at the carrier's world coordinates in
  simulation, with presentation flashes and beams projected from
  `AlternateFLH0` through `AlternateFLH4` in `artmd.ini` and weapon
  `OpenToppedAnim` (`GUNFIRE` on `PsychicJab`, `Virusgun`, `PsychicJabE`,
  `VirusgunE`) for weapons without an `Anim` of their own.
- Yuri Prime stays quiet inside. `OpenTransportWeapon=1` gives him
  `SuperPsiWave`, which has `AreaFire=yes`, and no source says what the wave
  does there. He can only get in after capturing an Allied war factory.
- The Battle Fortress keeps firing its own `20mmRapid` at its own range
  rather than letting short-range passengers override carrier range (a
  known Red Alert 2 quirk noted on ModEnc).
- An explicit `Attack` or `AttackGround` order on the Fortress is shared
  with passengers that can reach that target; `Stop` on the Fortress clears
  the carrier's target so passengers revert to auto-acquiring only within
  range. A moving, turning or Iron-Curtained Fortress still lets passengers
  fire.
- Under mind control, passengers keep their own side and shoot for whoever
  holds the carrier, as the C&C Wiki says. Mind-controlling passengers stop,
  and release any victims held before the carrier changed sides.
- When a Fortress is destroyed, passengers reuse the existing transport
  escape rule (`escape_transport` onto clear perimeter cells, or
  `die_inside` when sealed). The C&C Wiki notes that Battle Fortress
  passengers may die with the hull in retail Yuri's Revenge; this needs an
  original-game check.
- EMP does not exist in OpenYR yet. Passengers inside a Fortress are
  sheltered from area/splash blasts, ground radiation, Psychic Waves, Iron
  Curtain and direct hull beams.

The rules above follow archived ModEnc pages for `OpenTopped`,
`OpenToppedRangeBonus`, `OpenToppedDamageMultiplier`,
`OpenToppedWarpDistance`, `OpenTransportWeapon`, `FireInTransport` and
`OpenToppedAnim`, alongside the C&C Wiki Battle Fortress article and the
installed `RULESMD.INI` and `ARTMD.INI`.

## Tank Bunkers (#1859)

`NATBNK` (Yuri's Tank Bunker) carries `Bunker=yes`, `NumberOfDocks=1`,
`NumberImpassableRows=0`, `Capturable=false`, `Crewed=no`,
`HasStupidGuardMode=false`, `ImmuneToPsionics=no` and `AIBuildThis=no`.
`[CombatDamage]` sets `BunkerDamageMultiplier=1.3`,
`BunkerROFMultiplier=1.3` and `BunkerWeaponRangeBonus=2`. `[AudioVisual]`
sets `BunkerWallsUpSound=TankBunkerUp` and
`BunkerWallsDownSound=TankBunkerDown`.

- `Bunkerable` defaults to `yes` for vehicles and `no` for other types. A
  vehicle may enter only when it is a non-naval, non-aircraft `VehicleType`,
  `Bunkerable != no`, `Turret=yes`, `SpeedType` is neither `Hover` nor
  `Float`, not a harvester or deployable MCV, carries a combat weapon
  (primary, charge turret or gattling), is neither already bunkered nor
  unloading passengers, and has no Terror Drone parasite inside. ModEnc
  names the turret, `Hover` and the parasite. Leaving out `Float`,
  harvesters and construction vehicles is a choice. In the installed rules this admits `MTNK`, `HTNK`, `LTNK`, `APOC`, `TTNK`,
  `SREF`, `YTNK`, `FV` and `HTK`, and refuses `AMCV`, `SMCV`, `PCV`,
  `CMIN`, `HARV`, `SMIN`, `DRON`, `V3`, `BFRT`, `MGTK`, `TNKD`, `DTRUCK`,
  `MIND`, `SAPC`, `LCRF`, `YHVR`, `ROBO`, `TELE`, `CAOS`, `SHAD`, `SCHP`,
  `SCHD`, `ZEP` and all ships.
- Entering a Tank Bunker centres the vehicle on the bunker footprint,
  retains it as a selectable unit with its turret, reload, veterancy,
  passengers and any attached Crazy Ivan bomb, raises the protective walls
  (`Event::BunkerWalls { up: true }`, `BunkerWallsUpSound`), and applies
  `BunkerWeaponRangeBonus`, `BunkerDamageMultiplier` and
  `BunkerROFMultiplier`.
- `BunkerROFMultiplier=1.3` divides the reload, as ModEnc says on the pages
  for the key and for `Bunker`, and as `OccupyROFMultiplier=1.2` was measured
  to do (#1205). OpenYR rounds up, `ceil(rof / rate)`. That rounding still
  needs an original-game timing.
- `BunkerWeaponRangeBonus` is 2 when the rules leave it out, and the sign of
  `BunkerDamageMultiplier` does not count.
- A bunker with a foundation of one cell lets nobody in. The hull comes to
  rest facing the bottom left of the screen. `NumberImpassableRows` is read
  and not used, because a vehicle is put into the middle as soon as it stands
  beside the bunker. An armed bunker, which the installed rules do not have,
  keeps firing with a vehicle inside, and ModEnc says it would stop.
- Non-penetrating weapons aimed at a bunkered vehicle hurt the bunker
  instead (evaluated against the bunker's armor), and splash blasts from
  non-penetrating weapons spare the bunkered vehicle. Warheads with
  `PenetratesBunker=yes` (`ORCAAP`, `DiskWH`, `Crush`, `Super` in
  `RULESMD.INI`) aimed at an occupied Tank Bunker redirect onto the vehicle
  inside (evaluated against the vehicle's armor) and spare the bunker while
  occupied; against an empty bunker they hurt the bunker normally. A
  warhead that does nothing to the armour of the bunker does not reach
  inside. Weapons of less than a cell and a half cannot be aimed at the
  vehicle, and split shots (`ShrapnelWeapon`) hit the bunker. In
  `RULESMD.INI`, `PenetratesBunker=yes` also appears on `[DroneJump]` as a
  weapon key rather than on `[Parasite]`; OpenYR treats parasite bites
  already inside a host as penetrating and refuses parasited vehicles at
  the bunker door. `RadSiteWarhead` has no such key, so ground radiation
  (#1853) does not reach a tank in its bunker.
- A bunkered tank holds position on out-of-range `Attack` orders, refuses
  `Deploy`, stays inside on `Stop` or `AttackMove` onto the bunker
  footprint, obeys walls (#1888) and ground-fire limits, and exits onto a
  free perimeter cell on `Move` outside the footprint, `AttackMove`
  outside the footprint, or `Evacuate` (`D` or re-clicking the selected
  bunker).
- Loaded `FV` and `HTK` transports may enter and keep their passengers
  safely inside, while boarding and unloading are blocked until the
  vehicle exits.
- A mind controller that can take buildings takes the vehicle out of a
  loaded bunker, and the bunker only when it is empty. That is what the C&C
  Wiki says of Yuri Prime. The vehicle stays inside until it gets another
  order.
- When a Tank Bunker is destroyed or sold, the footprint clears and the
  occupant survives on clear ground with its reload and orders intact. No
  source describes this, so it is an OpenYR choice.
  When a bunker is captured (under authored `Capturable=true` or mind
  control) or loses its owner, the walls lower and the vehicle exits onto
  a free perimeter cell if one is available. A vehicle that changes sides
  inside can drive out, and cannot shoot the bunker around it.
- `NATBNK` uses `SpecialAnim` (`NATBNK_A`) and `SpecialAnimTwo`
  (`NATBNK_B`) rising from `Start` to `LoopStart` and holding, plus
  `SpecialAnimThree` (`NATBNK_A2`) and `SpecialAnimFour` (`NATBNK_B2`)
  lowering in reverse (`Reverse=yes`), with `Damaged` variants at frames
  `10..=19`. OpenYR splits the back wall (`NATBNK_B`) behind the bunkered
  vehicle and the front wall (`NATBNK_A`) over the vehicle via `roof_start`,
  with house colour remap following the bunker's owner. Original-game frame
  pacing and wall-colour details remain to be verified against a running
  copy.

The Tank Bunker rules follow archived ModEnc pages for `Bunker`,
`Bunkerable`, `BunkerDamageMultiplier`, `BunkerROFMultiplier`,
`BunkerWeaponRangeBonus`, `PenetratesBunker`, `NumberImpassableRows`,
`BunkerWallsUpSound` and `BunkerWallsDownSound`, alongside the C&C Wiki
Tank Bunker article and the installed `RULESMD.INI` and `ARTMD.INI`.

## Service depots and shipyard repairs (#1885, #1881)

New matches let a `UnitRepair=yes` building repair vehicles of its own
side. A `Naval=yes` one, the three shipyards, takes ships. The others,
the three Service Depots and the tech outpost, take ground vehicles and
hover vehicles. A match restarted from an older save keeps the earlier
behaviour, where a depot only takes off a Terror Drone.

### Keys

| Key | Where | Meaning |
| --- | --- | --- |
| `UnitRepair` | building | It has one repair dock |
| `Naval` | building | The dock takes ships |
| `Powered` | building | `yes` stops the dock while its side is short of power |
| `DockingOffset0` | art | Where the dock is, in leptons from the centre |
| `RepairStep` | `[General]` | Health per step |
| `URepairRate` | `[General]` | Minutes between steps |
| `RepairPercent` | `[General]` | Share of the price a step costs |
| `Cost`, `ConsideredAircraft` | vehicle | The price, and `yes` is never taken |
| `SpecialAnim`, `SpecialAnimTwo`, `SpecialAnimThree` | art | Opening, working and closing pictures |

The installed rules, read on 2 January 2027, give a `RepairStep` of 8, a
`URepairRate` of .016 minutes (15 ticks when rounded up) and a
`RepairPercent` of 15%. Only the yards say `Powered=false`, and the depots
say nothing, so a blackout stops none of them. OpenYR names none of these
values or types in code.

### A repair

The order is the ordinary order for entering a building. The vehicle
drives beside the building and, when the dock is free, straight onto it.
It then gains `RepairStep` every `URepairRate` minutes, the first after
one full interval, and pays for each step. A step costs
`Cost / (Strength / RepairStep)`, rounded down, times `RepairPercent`,
rounded down again and at least one credit, as
[ModEnc on RepairPercent](https://modenc.renegadeprojects.com/RepairPercent)
gives it. The price is that of the type, so an Industrial Plant does not
change it. A side that cannot pay a step keeps its vehicle on the dock,
and the step happens on the first tick it can.

When the vehicle is whole it drives off to the nearest free cell beside
the building that it can drive straight to, and then to the building's
rally point if it has one and the vehicle has no order.

Every building with a repair dock takes a rally point from the player.
The [wiki page on the Soviet Service
Depot](https://cnc.fandom.com/wiki/Soviet_Service_Depot_(Red_Alert_2))
and the [notes of Red Alert 2 patch
1.004](https://cnc-comm.com/red-alert-2/downloads/patches/1.004) say depots
gained them then. The tech outpost takes one as well. It repairs by the
same `UnitRepair=yes` key, nothing in the rules sets its dock apart, and
the [wiki page on it](https://cnc.fandom.com/wiki/Tech_outpost) calls it
basically a Service Depot with a defence. The cell must be outside the
foundation and one the dock's vehicles could stand on, where a fence is
open to a side that can flatten it, as at a War Factory. Stop clears the
point and so does a change of side. A match restarted from an older save
refuses it.

The player hears `EVA_Repairing` when the dock takes their vehicle and
`EVA_UnitRepaired` when it is whole. The building plays `SpecialAnim`
once, loops `SpecialAnimTwo` while it works and plays `SpecialAnimThree`
once afterwards, all three over the vehicle on its dock. The art gives
most of them `SpecialAnimYSort=543`. The Soviet depot gives no `YSort`
and is drawn the same way.

The art comments beside `GADEPT_A` and the `NADEPT_C` entries say `End=`
counts frames rather than naming the last one, and [ModEnc on
End](https://modenc.renegadeprojects.com/End) and
[Start](https://modenc.renegadeprojects.com/Start) agree. That fits the
depot and yard sheets but not the tech outpost. `CAOUTP_A` has `Start=1
End=10` and `CAOUTP_AD` has `Start=11 End=20` on a sheet of two ten-frame
sequences, so a count would run past the end. In the two clips played once,
`0 < Start < End` is therefore read as numbered from one, with `End=` the
last frame. This is a reading of the installed sheets that no public page
gives. It would misread a counting clip whose `Start=` were above zero and
below its `End=`, which no installed dock has.

### What public sources settle

[ModEnc on UnitRepair](https://modenc.renegadeprojects.com/UnitRepair),
[RepairStep](https://modenc.renegadeprojects.com/RepairStep),
[URepairRate](https://modenc.renegadeprojects.com/URepairRate),
[NumberOfDocks](https://modenc.renegadeprojects.com/NumberOfDocks),
[DockingOffsetX](https://modenc.renegadeprojects.com/DockingOffsetX),
[Dock](https://modenc.renegadeprojects.com/Dock),
[Powered](https://modenc.renegadeprojects.com/Powered),
[SpecialAnim](https://modenc.renegadeprojects.com/SpecialAnim) and
[ConsideredAircraft](https://modenc.renegadeprojects.com/ConsideredAircraft)
support the rules.

- A repair dock holds one vehicle. `NumberOfDocks` does not add more.
- The [Red Alert 2
  manual](https://oldgamesdownload.com/wp-content/uploads/manuals/command-and-conquer-red-alert-2_win_manual_en_8mo.pdf)
  says several units sent at once queue and are repaired one at a time.
- The [SovietRedNemesis guide to Yuri's
  Revenge](https://gamefaqs.gamespot.com/pc/476890-command-and-conquer-red-alert-2-yuris-revenge/faqs/14539)
  says a depot removes a Crazy Ivan's bomb and a Terror Drone, needs
  credits, and that a shipyard repairs ships.
- The [wiki page on the Allied Service
  Depot](https://cnc.fandom.com/wiki/Allied_Service_Depot_(Red_Alert_2))
  says repairs stop without credits.
- Selling a vehicle on a depot was removed in Yuri's Revenge 1.001 and is
  not built.

### Which vehicles a dock takes

A vehicle of the dock's owner that is damaged, has a Terror Drone inside
or carries a bomb its side can see. The cursor is the entry cursor. A
whole vehicle with nothing wrong gets the ordinary cursor, an enemy depot
the attack cursor. Infantry, aircraft and `ConsideredAircraft=yes`
jumpjets are never taken, and a land dock never takes a ship. A vehicle
under mind control is taken at its controller's depot.

A drone dies when its host reaches the dock, and a bomb comes off then
too, at no cost, whether or not the vehicle is damaged. A visit with
nothing left to repair ends at once, with no announcement.

### What ends a repair

Any new order drives the vehicle off and then carries the order out, and
it keeps the health it gained. A change of the vehicle's side drives it
off, and so does a blackout at a `Powered=yes` dock. With no free cell
beside the building that it can drive to, a vehicle that crushes
soldiers leaves over an enemy one. Any other stays on the dock, stops
repairing and leaves as soon as a cell opens, with the last order it was
given. Meanwhile the dock still takes off bombs and drones. Selling or
destroying the building leaves it where it stands. One that was between
cells goes on to the cell it had reserved if another vehicle has taken
the one it is in. While it is on the dock it can be shot, but looks for
no target of its own, also when it waits there with an order, and cannot
be crushed. While it drives on or off, mind control and parasites cannot
reach it. A vehicle on a dock does not let its passengers out.

The [wiki page on the
Engineer](https://cnc.fandom.com/wiki/Engineer_(Red_Alert_2)) says a
vehicle docked at a captured depot goes with it, as docked planes go with
their airfield, while a Harvester at a captured refinery keeps its side.
So a building that changes sides, by an Engineer, by mind control or on
release from it, takes for good the vehicle of its own side that stands on
its dock. The vehicle keeps its health, rank and passengers, forgets its orders, lets go
of anybody it controls, and everything aiming at it stops. The new side
can order it, counts it against a build limit and pays for the rest of the
repair. The page does not say whether shipyards behave the same, and here
they do.

No public source settles these, so they are choices. A vehicle still
driving on or off does not stand on the dock, so it keeps its side and
leaves. A vehicle somebody holds by mind control stays with its controller
and drives off, since the controller holds it and the building does not.
Passengers keep their own side, as in a transport taken by mind control.
Only the player's transports carry anybody, so a computer that takes a
loaded one cannot let them out, and they get out only if it is destroyed
with room beside it.

### OpenYR choices

Nothing public settles these, so they are the simplest sensible
behaviour.

- The bomb comes off the moment the vehicle is on the dock rather than
  with the first step.
- A bomb opens the dock only once its side can see it, or the cursor
  would give it away. An order already given goes on if the bomb drops
  out of sight.
- Of the vehicles waiting beside a free dock, the one built first goes
  next, whichever arrived first. Waiting vehicles that stopped short look
  for a way again every 16 ticks.
- A side without credits waits, with no "insufficient funds" line.
- The last step costs a full step even when it adds less health.
- A neutral or computer-owned depot serves its owner. Allied players
  cannot use each other's depots, since nothing here shares buildings.
- A harvester stays idle after its repair.

### Not yet done and not compared

Nothing here has been compared with a running copy of the original game.
Computers never send a vehicle to a depot (#1889).
[ModEnc on WeaponsFactory](https://modenc.renegadeprojects.com/WeaponsFactory)
says most damage to a vehicle on a factory that also repairs passes to
the building, which is not built for the shipyards. The "insufficient
funds" line and aircraft repair are missing too. Amphibious hover transports
repair at both shipyards and Service Depots since roster 14.
The closing picture is not restored by loading a save.
The working loops read `LoopEnd=` as every looping clip does, so the depot
and outpost loops stop a frame short of their sheets' sequences. Whether
the original plays that frame is not known.

```sh
cargo test -p yr-sim --lib depot::
cargo test -p yr-app --bin openyr roster::depots
```

## Hover movement and the Robot Tank (#1857)

New matches move a vehicle with `SpeedType=Hover` or the hover `Locomotor=`
as a hovercraft. That covers the four in the installed rules (`ROBO`, `LCRF`,
`SAPC`, `YHVR`). Roster 13 offers `ROBO` to Allied countries after the
Robot Control Center (`GAROBO`), and roster 14 adds the three amphibious
transports (#1850).

### What public sources settle

These rules come from the installed `rulesmd.ini` and `artmd.ini`, the ModEnc
pages of the keys they name, and the Command & Conquer Wiki articles on the
Robot Tank and the Robot Control Center.

- Hover vehicles cross land, shores, ore and water at the `Hover=` rate of the
  land type: 50% on clear, rough and ore cells, 75% on roads and shores, 100%
  on water, 0% on rock. Walls and cliffs stop them.
- On a straight line the pace rises to `HoverBoost` (150%). It takes
  `HoverAcceleration` minutes to reach full speed and `HoverBrake` minutes to
  slow down for the stop, at 900 ticks a minute. `Accelerates=no`, which the
  Robot Tank has, skips both.
- Vehicles with `PoweredUnit=yes` need a standing building of their own side
  whose `PowersUnit=` names them. The Robot Control Center also stops while
  its side is short of power, because it is `Powered=yes` and `TogglePower=`
  is not `no`. ModEnc says that no player can switch a building off by hand in
  Red Alert 2, so there is no such order.
- Without one, a Robot Tank over water sinks at once. One on land stands
  still, goes dark, holds its fire and takes no orders until a centre works
  again. The rule is the same for the computer and for neutral sides.
- `DeactivateSound`, `ActivateSound` and `VoiceSelectDeactivated` play at
  those moments for units the player can see or select.
- Submarines torpedo a hovercraft over water, and Destroyers and tanks shoot
  it with their guns. Commandos use their gun rather than C4. Terror Drones
  reach it on land only. Those answers come from `NavalTargeting=` as for
  boats.
- A Robot Tank cannot be mind controlled and takes no radiation
  (`ImmuneToPsionics`, `ImmuneToRadiation`). It crushes infantry, a Battle
  Fortress crushes it, a Tank Bunker refuses it, and a Service Depot repairs
  it. The transports are `Naval=yes` and use the shipyard. They also use a
  Service Depot, because `MovementZone=Amphibious` opens every dock.
- Ships and hovercraft that move over water leave the `[General] Wake=`
  animation. Submarines and Dolphins do not.

`IsTilter=` is left alone. ModEnc says the game does nothing with it, and that
only the drive, tunnel and ship locomotors tilt on slopes.

### Choices and gaps

- The pace changes along straight steps and falls back to full speed on a
  turn. The brake works on the last cell of a route. The original's drift and
  turning circle have not been measured.
- A stopped Robot Tank rests on the ground and has forgotten its orders when
  it starts again.
- Shots leave and strike a hovercraft at `HoverHeight`, without the bob.
- The height of the bob is a visual choice made from `HoverHeight`, `HoverBob`
  and `HoverDampen`. Lift, bob and wakes are drawing only. They never reach the
  simulation or its hash.
- A Robot Tank on its way out of a factory, or onto or off a dock, finishes
  that before it stops. One already standing on a dock stays there.
- A land type without `Hover=` counts as 100%, as it does here for `Foot=` and
  `Track=`. ModEnc gives 0% for a missing value. The installed rules name all
  of them.
- How often a wake appears (every fourth tick) is an OpenYR choice. ModEnc
  speaks of objects on or over water. Aircraft leave none here. Wakes are
  drawing only, so a match from an older save shows them too.
- A War Factory takes no rally point on water, although a Robot Tank could
  reach one.
- OpenYR does not keep the water under a bridge apart from the bridge itself,
  so `TooBigToFitUnderBridge=` does nothing yet.
- Water mines do not exist here yet, and neither does the Giant Squid (#1852).
- The computer does not build `GAROBO` or `ROBO` (#1889).
- Nothing here has been compared with a running copy of the original.

```sh
cargo test -p yr-sim --lib hover::
cargo test -p yr-app --bin openyr robot
```

## Amphibious hover transports (#1850)

Roster 14 appends the three amphibious hover transports after the Robot Tank
of roster 13: Allied Amphibious Transport (`LCRF`, `GAYARD`, `TechLevel=4`,
`Cost=900`, `Armor=light`, `Size=16`, `Crusher=no`, `Cameo=LANDICON`),
Soviet Armored Transport (`SAPC`, `NAYARD`, `Image=TRS`, `TechLevel=2`,
`Cost=900`, `Armor=heavy`, `Size=15`, `Crusher=yes`, `Cameo=SAPCICON`), and
Yuri Amphibious Transport (`YHVR`, `YAYARD`, `TechLevel=2`, `Cost=900`,
`Armor=heavy`, `Size=15`, `Crusher=yes`, `Cameo=YHVRICON`). Earlier rosters
omit them and keep their slot indices, setup fingerprints, save bytes, hashes
and behaviour.

### What public sources and installed rules settle

The values come from the installed `RULESMD.INI` and `ARTMD.INI`, and what
each key does from its ModEnc page.

- [Passengers](https://modenc.renegadeprojects.com/Passengers),
  [Size](https://modenc.renegadeprojects.com/Size) and
  [SizeLimit](https://modenc.renegadeprojects.com/SizeLimit): all three
  hover transports have `Passengers=12` and `SizeLimit=6`, carrying soldiers
  and tracked or hover vehicles up to total `Size` 12 where each individual
  passenger has `Size <= SizeLimit`. Their own `Size` is 16 (`LCRF`) or 15
  (`SAPC`, `YHVR`), so they cannot board each other, and `Naval=yes` ships
  cannot board them. A vehicle without `Size=` counts as 1.
- [OpenTopped](https://modenc.renegadeprojects.com/OpenTopped): none of the
  three hover transports sets `OpenTopped=yes`, so passengers inside cannot
  fire out. An `OpenTopped=yes` Battle Fortress (`BFRT`, `Size=6`) riding
  inside a hover transport keeps its soldiers inside silently until it
  unloads.
- [PipScale](https://modenc.renegadeprojects.com/PipScale): all three set
  `PipScale=Passengers`. OpenYR draws 12 pip boxes wrapped onto two rows
  above the selected health bar, filling each passenger's `Size` in seats.
  The page gives vehicles other pictures than soldiers, the sixth and fourth
  frames of `pips2.shp`. OpenYR draws the same box for both.
- [DeployTime](https://modenc.renegadeprojects.com/DeployTime): the
  installed rules set `DeployTime=.022` on `LCRF`, `SAPC`, `YHVR`, `FV` and
  `HTK`, and the page calls it the time a transport needs to let its
  passengers out. OpenYR parses it and does not use it. It lets one out every
  15 ticks, which is `[Unload] Rate=.016` and was measured in #1148 and #1149.
- [ShipSinkingWeight](https://modenc.renegadeprojects.com/ShipSinkingWeight):
  only types with the Drive or Ship locomotor and a `Weight` above 3 sink. The
  transports hover and have `Weight=1`, so one that is lost on water blows up.
- ModEnc lists `NoManualEnter` and `NoManualUnload` as keys of the Ares
  add-on. The original game does not know them, and OpenYR does not read them.
- [TooBigToFitUnderBridge](https://modenc.renegadeprojects.com/TooBigToFitUnderBridge):
  sends a vehicle away that stops under a bridge. All three set it to `true`.
  OpenYR parses it and does nothing with it, because it does not know where a
  bridge passes over a cell.
- [MovementZone](https://modenc.renegadeprojects.com/MovementZone): all
  three have `MovementZone=Amphibious`, `Naval=yes`, `SpeedType=Hover` and
  the hover locomotor. They build from their side's shipyard (`Factory::Naval`),
  respect shipyard rally points on water, cross land, beach and water, leave
  `WAKE1` wakes over water, render voxel bodies with ground/water shadows,
  and repair at both shipyards and Service Depots.
- [EnterTransportSound](https://modenc.renegadeprojects.com/EnterTransportSound)
  and [LeaveTransportSound](https://modenc.renegadeprojects.com/LeaveTransportSound):
  all three set `EnterTransport` and `ExitTransport`, alongside their
  side-specific `VoiceSelect` and `VoiceMove` lines, `MoveSound=LandingCraftMoveStart`,
  `DieSound=GenVehicleDie`, and `CrushSound=TankCrush` on `SAPC` and `YHVR`.

### Vehicle boarding, unloading and stateful passengers

- Tracked and hover vehicles (`Role::Combat` and `Role::Harvester`) may
  board any friendly transport whose `SizeLimit` fits their `Size` when
  vehicle transports are enabled for the match. That includes Terror Drones
  (`Size=2`, which also fit `HTK` with `SizeLimit=2`), harvesters carrying
  ore, MCVs, Robot Tanks while active, idle Master Minds, and Battle
  Fortresses carrying infantry.
- Transports parked on a `Ground::Beach` shoreline tile accept boarding from
  adjacent dry land cells without cutting corners across cliffs or walls,
  and unload vehicles and infantry onto adjacent passable non-water cells.
- Nobody gets in or out over `Ground::Water`, not even a hovering passenger
  such as a Robot Tank. A transport that is on water when somebody is ordered
  aboard comes ashore for them. SRN's guide says of a Chrono Legionnaire that
  the transport "will move next to the Chrono Legionnaire first". OpenYR sends
  it to the free land nearest to the passenger that it can reach, at most 8
  cells away from them, and the order is refused when there is none. The
  passenger waits at that cell, and another order to the transport calls the
  boarding off.
- A transport lost over `Ground::Water` takes everybody inside with it,
  including soldiers riding inside a carried Battle Fortress. Destruction on
  land or beach lets surviving vehicles escape onto distinct free non-water
  neighbour cells and infantry onto remaining slots; any passenger with no
  free cell dies inside.
- Units that cannot board are Terror-Drone-infested vehicles, mind-controlled
  vehicles, active mind controllers (including a Battle Fortress carrying an
  active mind controller), deployed or packing/deploying units (`stance` or
  `pending_yard`), deactivated powered vehicles (such as a Robot Tank without
  a working Robot Control Center), and vehicles currently on a repair dock or
  inside a Tank Bunker.
- Ordering a vehicle that is on its way to a repair dock or Tank Bunker to
  board cancels the old order cleanly. On admission, transient vehicle orders
  (attack, guard, harvest target, drive/hover motion, turret aim, boarding
  and unloading state) are cleared while harvester ore (`bails` and `cargo`)
  and nested passengers stay intact. Incoming weapon, burst and defence
  targets aimed at the boarded unit are cleared.
- A vehicle carrying a Crazy Ivan bomb may board; the bomb fuse waits while
  inside the transport and an overdue bomb detonates once the vehicle
  unloads.
- A Grinder pays for the transport and for everybody inside it, also for the
  soldiers of a Battle Fortress that rides along.
- SRN's [player guide](https://gamefaqs.gamespot.com/pc/476890-command-and-conquer-red-alert-2-yuris-revenge/faqs/14539)
  to the original says the same about bombs, infested vehicles, Terror Drones,
  mind controllers and the units they hold.

### Choices and gaps

- Whether `DeployTime=.022` adds a ramp open/close delay on top of
  `[Unload] Rate` has not been measured in the original game.
- Whether a vehicle with a pending dock or bunker visit cancels its order
  immediately on a board click matches OpenYR's general order-replacement
  rule; original-game precedence has not been compared.
- Whether a vehicle unloading from a beach onto land takes a different turn
  or exit cadence from infantry has not been measured in the original game;
  OpenYR uses the same reverse-order staggered exit (`[Unload] Rate`) and
  distinct-cell reservation.
- The Passengers page says that a transport without the key holds as much as its
  own `Size`, and its table gives 0 as the default. OpenYR takes such a type
  for no transport. No installed transport leaves the key out.
- No source says what becomes of the passengers of a hover transport that is
  lost on water. OpenYR counts them as lost, as with any place they cannot
  stand on.
- Computer players do not build or load amphibious transports yet (#1873).
- Nothing in this section has been compared with a running copy of the
  original game.

```sh
cargo test -p yr-sim --lib transport::
cargo test -p yr-app --bin openyr roster::transports
```

## Match score (#1923)

New matches count what each side builds, loses, destroys, earns and spends.
The numbers appear on the [screen after a match](front-menu.md#screen-after-a-match-1923).
Matches from before the counts existed keep their saves, hashes and result
card.

### What public sources settle

- [Insignificant](https://modenc.renegadeprojects.com/Insignificant) objects
  are ignored for scoring and killing. The installed rules set it on walls,
  civilians and most tech buildings.
- [DontScore](https://modenc.renegadeprojects.com/DontScore) objects do not
  count towards the score when they are destroyed. The installed rules set it
  on slaves and on the V3, Dreadnought and Boomer missiles.
- [Points](https://modenc.renegadeprojects.com/Points) is obsolete since
  Tiberian Sun, which uses `Cost`. For Red Alert 2 and Yuri's Revenge the page
  says kill or loss counts are used in skirmish and multiplayer. The
  [ModEnc2 page](https://www.modenc2.markjfox.net/Points) says the same and
  adds the economy. The value is still in the installed rules, and OpenYR does
  not read it.
- Two player guides
  ([GameFAQs](https://gamefaqs.gamespot.com/pc/476890-command-and-conquer-red-alert-2-yuris-revenge/faqs/14539),
  [DLH](https://www.dlh.net/ru/cheats/6343/command-conquer---red-alert-2.html))
  disagree and list the `Points=` values as the score for a kill. OpenYR
  follows ModEnc, because both wikis name what replaced the key.
- [Cost](https://modenc.renegadeprojects.com/Cost) is the price before
  country and factory discounts, and zero when a type has none.
- The [OpenTS manual](https://opents-developers.github.io/OpenTS/systems/leaving-a-match/)
  describes the Tiberian Sun screen. Captured buildings count as a kill for
  the taker and a loss for the owner. Units of the own side count as kills.
  Sold buildings count as neither. The score is the `Cost` of what was
  destroyed or captured plus five points for each bail of ore. Players who are
  still in the match come first, then the score decides.
- A [CnCNet forum test](https://forums.cncnet.org/topic/11651-what-are-the-values-used-to-calcualte-final-score-on-ts/) of Tiberian
  Sun found the same for a soldier shot by its own side, one kill worth its
  price.

### What counts

| Event | Count |
| --- | --- |
| A factory finishes a unit, or a finished building is placed | built |
| Starting units, free miners, vehicles from crates, clones, slaves, spawned planes, deployed and packed objects | nothing |
| A unit or building is destroyed | a loss for the side that holds it at that moment |
| A passenger, occupant or parasite dies inside something | a loss for its own side |
| The crew of a carrier that changes sides is lost | a loss for the crew's side |
| Sold, ground up, deployed, packed or used up by an engineer's job | nothing |
| A building is captured | a loss for the owner, a kill for the taker |
| The planes and the vehicle parked on it change sides with it | the same for each |
| A lethal hit, a crushed soldier or a parasite's victim | a kill for the side of whoever did it |
| A plane is shot down | one kill and one loss when it hits the ground |
| Soldiers under an Iron Curtain, and a drone inside a vehicle there or under a sonic wave | kills for the side that fired it |

A kind with `Insignificant=yes` or `DontScore=yes` is never built, lost or
killed. Neutral objects count for whoever destroys them, and the neutral side
has no record.

The side of a shooter is the one it has when the hit lands. If it is gone by
then, the side it had when it left counts. That covers shells in the air,
sonic waves, C4 charges, Ivan bombs and planes that are still falling.

Income is ore, the allowance of a computer without miners, oil derricks and
the bonus for capturing one, money from crates, sales and the Grinder.
Spending is what production drew, minus refunds for cancelled orders, and
repairs. Starting credits are in neither, so they plus income minus spending
give the balance.

### Choices and gaps

- The score adds the `Cost` of what was destroyed or captured and five points
  for each delivered bail. Both rules come from Tiberian Sun. No public source
  gives the sum for Yuri's Revenge.
- Tiberian Sun gives survivors half the average of the others, at least 100.
  OpenYR leaves this out, as nothing says that Yuri's Revenge kept it.
- Deaths with nobody behind them are losses without a kill. These are the
  blast of a wreck or a falling plane, radiation on the ground, planes that
  lose their airfield, passengers who go down with a carrier and Robot Tanks
  that sink without power.
- A spawned plane that is shot down is a loss and a kill, although it was
  never built.
- Starting units that are lost can make losses exceed what was built.
- Nothing in this section has been compared with a running copy of the
  original game.

```sh
cargo test -p yr-sim --lib tally::
cargo test -p yr-app --lib frontend::score::
cargo test -p yr-app --bin openyr score_screen

## Drop crates (#1860)

A new skirmish has crates when Crates Appear is checked. The box starts as
`[MultiplayerDialogSettings] Crates=` says, or on when neither the map nor the
rules names it, and keeps the player's own choice from map to map. The match
stores the choice, so older matches, their saves and their restarts stay
without crates.

`yr-rules` reads `[CrateRules]`, `[Powerups]`, the vehicles with
`CrateGoodie=yes` and the sounds. `yr-sim` decides everything else. Every
draw comes from the random numbers of the match in tick order.

### What public sources settle

| Page | What it settles |
| --- | --- |
| [CrateRules](https://modenc.renegadeprojects.com/CrateRules) | The keys of the section and which of them only campaigns use |
| [CrateMinimum](https://modenc.renegadeprojects.com/CrateMinimum), [CrateMaximum](https://modenc.renegadeprojects.com/CrateMaximum) | How many crates there are at once |
| [CrateRegen](https://modenc.renegadeprojects.com/CrateRegen) | A crate that nobody finds moves after half to twice this many minutes |
| [Powerups](https://modenc.renegadeprojects.com/Powerups) | The fields of an entry. Its chance is its share of the sum. Money is the listed sum and up to 900 more. Armor, Firepower, Speed and Veteran give money to a finder that gains nothing from them. `Squad` gives money, and `Invulnerability`, `IonStorm` and `Pod` only play their animation |
| [CrateGoodie](https://modenc.renegadeprojects.com/CrateGoodie) | The order in which a free vehicle is chosen, the limit of 50 vehicles, and that a computer gets no `BaseUnit=` at random |
| [FreeMCV](https://modenc.renegadeprojects.com/FreeMCV) | The bailout conditions: no building, no `BaseUnit=` vehicle, more than 1500 credits and `Bases=yes`. The key itself does nothing in the original and defaults to always on |
| [UnitCrateType](https://modenc.renegadeprojects.com/UnitCrateType) | One vehicle for every such crate, also in place of the construction vehicle |
| [CrateRadius](https://modenc.renegadeprojects.com/CrateRadius) | Armor, Firepower, Speed and Veteran reach everybody around the crate. HealBase heals all that the finder owns |
| [Armor](https://modenc.renegadeprojects.com/Armor) | The value of an armour crate divides the damage |
| [Crate](https://modenc.renegadeprojects.com/Crate), [CrateImg](https://modenc.renegadeprojects.com/CrateImg), [WaterCrateImg](https://modenc.renegadeprojects.com/WaterCrateImg) | A crate goes when a unit moves onto it and another one comes. Its picture is centred like a building |
| [RadarInvisible](https://modenc.renegadeprojects.com/RadarInvisible) | The radar does not show an overlay with this key, as both crates have |
| [BaseUnit](https://modenc.renegadeprojects.com/BaseUnit), [HarvesterUnit](https://modenc.renegadeprojects.com/HarvesterUnit) | The lists behind the free construction vehicle and miner |
| [CrateBeneath](https://modenc.renegadeprojects.com/CrateBeneath), [CarriesCrate](https://modenc.renegadeprojects.com/CarriesCrate), [CrateTrigger](https://modenc.renegadeprojects.com/CrateTrigger) | Crates of campaigns and maps, which OpenYR does not have |
| [CratePromoteSound](https://modenc.renegadeprojects.com/CratePromoteSound) and its seven companions | The sound of each crate. `HealCrateSound` is in `[CrateRules]`, the others in `[AudioVisual]` |
| [Crate on the C&C wiki](https://cnc.fandom.com/wiki/Crate) | Vehicles, soldiers and ships find crates, a submerged one too. A bonus does not stack, and healing throws Terror Drones off |

Two sources differ in four places.

- The text of `CrateMinimum` takes the larger of the key and the number of
  players. A note on the same page says that this stopped with Tiberian Sun,
  and the comment in the installed rules says that there is normally one per
  human. OpenYR uses the key alone, held to `CrateMaximum`.
- ModEnc says that `FreeMCV` has no effect and that the original always acts as
  if it were on. OpenYR ignores the key too and depends only on `Bases=yes`,
  matching [FreeMCV](https://modenc.renegadeprojects.com/FreeMCV).
- ModEnc says that the rank reaches `CrateRadius`, and the wiki says 3x3 cells.
  OpenYR uses the radius.
- The wiki adds landed aircraft to those who gain a rank. OpenYR leaves them
  out only while they fly.

### Where crates lie

The first crates come within the first second of the match. A crate takes a cell at random from
all free ones inside `LocalSize=`. Such a cell is flat, has no building,
overlay, unit or other crate on it, and a ship can sail there or a tracked
vehicle can drive there. Trees, rocks and cliffs block a tracked vehicle, so
they rule a cell out. The next crate comes as soon as one is found or runs
out. Without a free cell the match looks again every 15 ticks. When
`CrateRadius`, `CrateMinimum`, `CrateMaximum` or `CrateRegen` is absent, the
match uses the published default of 2.5 cells, 1, 255 and 10 minutes.

Any living unit that drives, walks, hovers or sails into the cell opens the
crate. That includes computers and miners. Two that arrive on the same tick
are settled by the lower id. Aircraft never open one.

Shots do nothing to a crate. A structure can be placed on one, which removes
it without a prize, and another crate comes elsewhere.

### What a crate does

- Money goes to the owner of the finder.
- HealBase restores every unit and building of the finder's side, also those
  inside transports and garrisons, and throws parasites off.
- Reveal explores the whole map for the finder's side.
- Armor, Firepower, Speed and Veteran go to every unit on the ground within
  `CrateRadius` cells of the crate, friend, foe or neutral. Passengers gain
  nothing. A unit has each of the three bonuses once. They multiply with rank,
  a Tank Bunker and an open-topped transport, and a construction vehicle keeps
  them while it is a yard.
- Unit puts a vehicle beside the crate. `UnitCrateType` comes first, then the
  construction vehicle of a side without a base, then a miner for a side with a
  refinery and none, then any vehicle with `CrateGoodie=yes`.
- A crate on water whose entry says `no` in its third field gives money. So
  does a vehicle that has no room or would be one of more than 50.

A free vehicle and its structure join the type list of the match behind
everything else. Any side can set up the construction vehicle or Slave Miner of
another side that way. A computer without a base drives its free construction
vehicle to the nearest place with room and sets it up.

### What the player sees and hears

`CrateImg` or `WaterCrateImg` is drawn with the colours of the ground, its
shadow included, wherever the player can see the cell. The radar leaves it out.
The animation and the sound of the entry play at the crate when the player
sees it opened. A save does not keep an animation that is playing.

### Entries with a chance of zero

They never come up in the installed rules. When a mod gives them a share,
`Invulnerability`, `IonStorm` and `Pod` play their animation and do nothing.
`Squad` gives money, as in the original. The seven other entries give money in
OpenYR; Choices and gaps explains this simplification.

### Choices and gaps

- The sources do not say who wins when two units arrive together, what a shot
  does to a crate, or how often a full map looks again.
- Passengers gain nothing from an area prize. No source settles whether units
  inside a transport or building should count.
- A structure can be placed on a crate, which removes it without a prize. No
  source settles whether placement should be blocked instead.
- OpenYR gives money for `Gas`, `Tiberium`, `Cloak`, `Darkness`, `Explosion`,
  `ICBM` and `Napalm` when a mod gives them a share. This is a simplification.
  The Powerups page describes them as a gas warhead, an ore patch, cloak, map
  reshroud, two explosion types, a nuclear shot and a napalm hit. `Squad` is
  the only one of the zero-share entries that gives money in the original.
- OpenYR does not leave crates on trees or ore, and it does not ask whether
  anybody can reach the cell. A crate can lie on an island.
- A bonus crate that gives its finder money gives the units around it nothing.
- The computer does not look for crates. It finds one only when a unit of its
  happens to drive over it.
- A player who sets up a yard of another side still builds from the list of
  their own side.
- A vehicle that only an add-on adds comes out of a crate only when the match
  lists it. This keeps older saves loading after an add-on is installed.
- Crates of campaigns, maps, trucks and destroyed buildings do not exist.
- Nothing here has been compared with a running copy of the original game.

```sh
cargo test -p yr-rules --lib crates
cargo test -p yr-sim --lib crates::
cargo test -p yr-app --lib crate
cargo test -p yr-app --bin openyr crates
```
