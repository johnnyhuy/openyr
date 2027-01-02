# OpenYR match saves

This is OpenYR's own format, not a reader for the original game's saves.
The format captures every field of `yr-sim::Sim` without advancing the sim,
consuming RNG or draining events. `yr-sim` only converts bytes; the app
owns filesystem I/O and reconstructs the session and presentation.

## Envelope

All header integers are little-endian. A match file has this layout:

| Offset | Bytes | Value |
| --- | --- | --- |
| 0 | 8 | ASCII `OYRMATCH` |
| 8 | 4 | Match format version, 1 through 15 |
| 12 | 8 | Original setup seed |
| 20 | 8 | Setup compatibility fingerprint |
| 28 | 8 | Saved sim state hash |
| 36 | 1 | Outcome, 0 ongoing, 1 won, 2 lost |
| 37 | remainder | Version 1: simulation snapshot |
| 37 | 2 | Version 2: map-name byte length N, 1 through 255 |
| 39 | N | Version 2: installed map filename |
| 39+N | remainder | Version 2: simulation snapshot |

Version 3 records the shared starting-force profile
(#166), a bounded optional map filename, and explicit credits/unit overrides.
After the common 37-byte header:

| Offset | Bytes | Version-3 value |
| --- | --- | --- |
| 37 | 2 | Map-name byte length N, 0 through 255 |
| 39 | N | Installed map filename, absent when N is zero |
| 39+N | 1 | Option flags: bit 0 credits, bit 1 unit count |
| 40+N | 8 | Starting credits, signed integer |
| 48+N | 2 | Starting unit count, unsigned integer |
| 50+N | remainder | Simulation snapshot |

Zero flags select the rules defaults. An absent option must have a zero value
in its slot. Reserved flags, truncated fields, credits outside 0 through
1,000,000,000 and unit counts above 4096 are rejected before reconstruction.
The fixed metadata adds 11 bytes; the simulation payload limit remains 64 MiB.
The simulation schema is unchanged.

Version 4 adds participant configuration after the version-3 options: a
little-endian u16 JSON byte length, followed by that many UTF-8 bytes, then the
unchanged simulation snapshot. The length must be 1 through 4096 and fit the
actual input before decoding. The object contains exactly two participants
(name, country enum, color index, team and optional authored waypoint index),
Short Game, the native speed enum and optional `mobile_start` and
`mcv_repacks` flags. Only a disabled repacking rule writes `mcv_repacks`
(#1020). Its absence preserves the Deploy key in older matches. A moving
yard uses the vehicle's existing target and route fields. Selection and
pending mouse clicks stay local to the window.

The optional number `roster` says which list of units the match offers
(#1814). List 1 adds seven vehicles, 2 four infantry types, 3 the V3
Launcher, Terrorist and Demolition Truck, 4 the Yuri Clone and Master Mind
(#964), 5 three shipyards (`GAYARD`, `NAYARD`, `YAYARD`) and the first ship
per side (`DEST`, `SUB`, `BSUB`, #1850), 6 the Crazy Ivan (#1849), 7 the
dogs and the Terror Drone (#1852), and 8 the Intruder and the Black Eagle
(`ORCA`, `BEAG`, #1851). Lists before 8 keep `GAAIRC` and `AMRADR` on
`Role::Combat`, so their setup keys stay the same. Each one keeps everything before it. New
matches write the last one. An earlier one keeps its number when the save is
written again. Without `roster` the match has the list from before #1814,
and it stays absent when the save is written again. The list sets the kind
number of every unit and is part of the setup key, so the loader reads it
first and rebuilds that list. It makes no extra attempt for any other list.
Versions 1 to 3 have no configuration and always mean the first list. A new
match therefore writes version 4 or 5 even with every other setting at its
version 3 value. A number above the last one is refused as a newer save, and
an OpenYR from before #1814 refuses the field.

Only roster 2 and later lists carry `PrerequisiteOverride`, and a sidebar
definition without one omits the field. Rosters 0 and 1 ignore the setting on
every type, including one that an add-on or a map put on an older unit, so a
match with either list keeps its prerequisites and its setup key.

The tests build a match of each older kind with the current code and list 0,
then save and load it with an unchanged setup key and bytes. List 1 is newer
than all of those kinds, so the tests load it with the current kind only. The review of #1814 part 1 also loaded 156 real saves from commit
`489d2c3f`, for Germany, Russia and Yuri, with one and two computers, both
starts, and an add-on vehicle or none. Each kept its key and vehicles. Each
also kept its bytes, apart from matches older than transports, which gain the
transport rules on loading as they did before #1814. Those saves hold game
data, so they are not in the repository.

New mobile skirmishes set the flag (#935). An omitted flag selects the
prebuilt setup and remains omitted when written again. A computer waiting
to deploy saves its vehicle kind, yard kind and building specification in
`opening`. The simulation validates and hashes this order until it runs.
The field is absent after deployment and on older controllers.

Unknown fields/enums, malformed JSON,
out-of-range values and conflicting choices fail before reconstruction.
Names are bounded by 32 characters and 96 bytes, with no controls or blank-only
values. See [front-menu.md](front-menu.md) for supported choices and limitations.

Version 5 uses the same layout with a required `second_computer` participant
and a simulation that has both computer controllers. The second computer uses
owner 3. The app checks these owners before restoring. Both computers and the
human must use independent teams, colours and starting cells.

Two-player matches at the Very Fast default use profile 4 (#951).
Versions 1 through 3 imply Normal (15 Hz) and the original participants.
Their setup fingerprints and starting options are unchanged. Menu
loads report validated map/configuration before expensive reconstruction, so
the loading screen uses the saved country's artwork and player labels.
Save/load and restart retain all settings. Infantry activity can extend
the match envelope. The simulation payload and state hash stay unchanged.

The map reference is a bounded ASCII filename with letters, digits, spaces,
underscores, hyphens and dots. Leading dots, path separators, drive prefixes,
control bytes and invalid encoding are rejected before loading. A present
reference must resolve in the selected install. Version 2 requires a nonempty
name; version 3 uses zero length for direct setup or external-path sessions.
A map reference is loading metadata and does not alter the sim payload or hash.
A menu load reuses the asset catalog that resolved the saved map when
reconstructing the session (#825). The worker reports the map and options
before reconstruction. An authored check renames the map after that report
and verifies that the restored session still encodes to the same bytes.

Native front and pause menus rebuild the referenced map with the saved profile,
seed and overrides, then commit its name, terrain, sprites and session together
after the complete load succeeds. Failed or cancelled jobs retain the old match.
Explicit CLI loads continue to check their supplied map against the saved setup.
Restart retains the loaded profile, seed, overrides and simulation rules
(#844). Restarting a pre-Random2 save uses SplitMix and its original
movement. A new match from the front menu uses Random2, the shared-force
profile and the displayed controls.

An older snapshot can use the same automatic start cell for both participants
(#873). The loader tries that layout only for a two-player Auto map whose
first two numbered starts share a cell, and accepts it only when the setup
fingerprint matches. Restart uses the current distinct-cell assignment
with the saved seed, profile and controls.

Versions 1 and 2 remain readable. They reconstruct the prior Allied sandbox
with three computer guards, retaining its starting fingerprint. Version 1 uses
the supplied map; version 2 follows its recorded installed map in menus. Saving
an ongoing legacy session keeps its profile and envelope version. This preserves
the most recent three-guard profile; older incompatible engine configurations
still fail their setup fingerprint checks as described below.

The actual-handler regression checks 5000-credit, six-unit settings for both
owners through Start, save/load, malformed metadata, restart and return to setup.
A prior-release version-2 save and equivalent version-1 payload previously
loaded at EB1 tick 1, seed 42, hash `57dac47c915b074a`. That historical EB1 setup
is intentionally incompatible after the initial map health/heading corrections
below. The optional `OPENYR_LEGACY_SETUP_PROOF` fixture now verifies both old
files reject with a setup mismatch and that the source files are left
untouched (#370). A fresh three-guard EB1 save now round-trips
at hash `8b8f2f7caffd94b3` with calibrated vehicle timing (#933).
The historical-state comparison is described in [skirmish-setup.md](skirmish-setup.md).
Save files remain outside Git and are not distributed proof assets.

The simulation snapshot starts with `OYRSIM\0\0` (8 bytes), then a
little-endian u32 version (4 without exploration, 5 for two viewpoints or 6
for three), then UTF-8 JSON of `Sim`.
Fixed-point values are raw i32 integers with 256 units per cell; rule
decimals are raw i64 millionths. No floating point enters the payload.
JSON integer text preserves every bit of the tick. New matches store both
retail Random2 tables. Pre-Random2 snapshots store the full 64-bit SplitMix
state in `rng.state`. The app can reconstruct the earlier setup key and
verifies the saved state hash using that RNG format (#842). A resumed match
keeps the previous movement and projectile steps, SplitMix state and save
encoding. Current Random2 matches keep their existing encoding. Mismatched
setup keys, incompatible RNG formats and corrupted state hashes still fail.

New skirmishes store `vehicle_turn_rates` as an object whose `field_rates`
array follows unit-kind order (#951). Older snapshots with a `rates` array
(#933) or a bare array (#885) keep their original turn and travel budgets
through load and restart. Each profile has its own hash tag. The
simulation accepts at most 65,536 byte entries, one per possible kind tag.
The rates enter the state hash and stay out of the initial setup key.
The loader checks the table length against the session and compares the
rates when the reconstructed simulation has them.

A field vehicle partway through a drive turn stores the waypoint heading
in the optional byte `drive_turn` (#1261). Stop can clear the route and
a new order can replace it before that heading is reached. The byte
participates in the state hash while present. Previous saves omit it
and reconstruct the next step from the existing facing and route.
The loader rejects a completed heading, an absent turn rate, a unit
off the field or a conflicting exit, unloading or deployment state.

If a rounded step would change the bearing to the same waypoint, a
tracked vehicle stores that point in `drive_leg` (#1571). It contributes
to the hash only while present. The next movement step consumes it.
A new waypoint requires fresh alignment. The loader checks the route,
turn rate and remaining direction, and rejects simultaneous steering.
An attack-move can carry the same point while its destination matches
the guard order and it has no combat target (#1577).
A pursuit can carry the point while the attack target still exists
(#1581). The loader checks the target ID and the waypoint separately.
The target may have moved since the route was chosen. Firing or losing
the target drops the point. The record layout stays the same, though
older readers can reject a saved pursuit with a pending waypoint.
New matches save `attack_move_ranges` (#1886). An empty table still
enables the normal weapon range cutoff. Entries map hunter kinds to
positive, bounded lepton ranges from their range-only secondary weapon.
The table has its own state hash tag and stays outside the setup
fingerprint. Earlier saves omit it and continue their previous pursuits
after load or restart.

New matches save which vehicles fire on their way in `passing_fire` (#1897).
It holds their `kinds` and `every`, the ticks from one look around to the
next, from 1 to 10,000. An empty set of kinds records that the match uses the
rule. A unit saves the id of whom it fires at without an order in `passing`.
Both affect the state hash and are left out of the historical setup
fingerprint. Earlier saves have neither, and their vehicles go on firing only
at a standstill, also after a restart.

New matches save the kind indices with `CanApproachTarget=no` in
`stationary_guards` (#1814). An empty set records that the match uses the
rule. A unit saves `stationary_attack` while tracking a target it acquired
on guard. Both fields affect the state hash and are omitted from the
historical setup fingerprint. Earlier saves omit both fields and keep
their pursuit behavior on load and restart.

New matches save the orders from the keyboard in `orders` (#1921). It holds
the guard area of each kind in leptons, the kinds that attack on guard only,
and the delays and limits from the rules. `guards` has an entry for each unit
on guard with its side and a place or the id of what it guards. `cheered` is
the tick of the last cheer. Both are left out when there are none. A save is
refused when a guard is missing, dead, deployed or in the air, or guards
itself, a place outside the map, or something that is gone or on another
side. It is also refused when it names a kind that the match does not have, or
one that attacks on guard only and has no area. The table has its own
state hash tag and stays outside the historical setup fingerprint. Earlier
saves omit it and refuse the orders after load or restart. Camera bookmarks
and the marks on the radar are not part of a save.

A miner can also carry a pending waypoint while travelling (#1587).
The route must end at the current target. An outbound route ends at
the chosen deposit. A returning miner carries cargo and heads to a
perimeter cell. A destroyed host can disappear after the movement phase,
so the next gathering phase checks for a live refinery. Loading and
unloading cannot carry this waypoint. Older readers can reject saves
with a pending miner waypoint.

Earlier saves omit the point and calculate the next heading from the
remaining distance.

For matches with yard turns, Restart checks the original setup key when
choosing the [starting positions](skirmish-setup.md#which-starting-points-fill-first).
The terrain keeps separate exit rules for barracks (`land.walk_out`) and
war factories (`land.roll_out`). Each affects the state hash and sits
outside the setup key. A missing flag keeps the previous instant exit.
On The Alamo, restarting from tick 14 reproduced the tick 1 bytes for
three sides across three earlier opening layouts. The oldest set omitted
the flag and placed recruits outside immediately (#1073).

A player barracks or war factory may store a `rally` cell (#1228), and so
may a shipyard or, in a match with a `docks` table, a building with a
repair dock (#1885).
A missing field leaves the old save bytes and hash unchanged. The
loader checks ownership, building role, footprint and terrain. It
ignores other buildings on the destination because one can arrive
after the order. Production takes the current host's destination on
release. The new unit keeps that move in `target`, so changing the
factory's orders later leaves units already walking alone.

During a [factory exit](shp.md#driving-through-the-arch), `rollout` holds
the host ID and door cell. The existing `landing` field reserves the first
outdoor cell. Validation checks the approach, the lane, unique reservations
and the host footprint if the building still exists. Destruction leaves
the unit free to finish the drive. Arrival clears both fields (#1212).

Field matches with `yard_turns` enabled (#1006) use a distinct state hash
tag. The switch and the initial facing of the opening vehicles are applied
after the setup fingerprint. Field saves without the switch still place
yards immediately, including after restart. A turning vehicle stores
`pending_yard` with the vehicle kind, yard kind and building specification.
The heading supplies the remaining distance. Saving validates the vehicle
and product and rejects conflicting orders. The order leaves the unit on
cancellation or placement. No pending field is written for other units.

While [packing](skirmish-setup.md#packing-before-driving-1265), the building
stores `packing` with the last visible tick, vehicle kind and specification,
and an optional destination. All four values enter the simulation hash.
The countdown selects the reversed frame, including after a reload.
The simulation validates the deadline, owner, role, product and map bounds.
Match restore checks the repacking rule, vehicle recipe and clip range.
Only a live packing order writes this field. A saved order has already
received its voice response. The route is checked again at handover.

The absence of the table preserves the earlier instant turns and grid
steps on both resume and restart, including Random2 matches from before
this change. Earlier worker refinery layouts retain their original setup
fingerprint on load and restart (#890). SplitMix saves cannot carry the table. Older readers reject
the new field. Loading a save leaves the file untouched.

Matches with separate missile payloads (#1400) save a launcher table by
unit kind. Its delay, secondary selection and effective weapon contribute
to the state hash. A flight stores the remaining launch ticks and the
initial point, kind and heading. The countdown affects future motion.
Loading rejects a countdown beyond its profile, a missile that moved before
release, or an inconsistent weapon, speed or raw payload damage. The
setup fingerprint retains the original trigger. Older matches without
the table keep their previous firing behaviour. Older builds cannot read
snapshots containing the new fields.

A launcher with positive acceleration (#1403) also saves its capped
rate in millionths of a lepton per tick squared. Each such flight saves
speed and two signed travel remainders at the same precision. The rate,
launch kind, speed and remainders contribute to the state hash. The loader
checks that the flight matches its profile, speed stays at zero through
lift and then follows the rate up to the cap, and each remainder is
smaller than a lepton. Older constant-speed flights omit these fields
and keep their previous timing and hashes.

For launchers with slot timing (#1404), the profile includes the
regeneration interval and an optional gap before a second shot. A unit
with spent slots saves their two countdowns and any pending target and
wait. These fields affect future simulation and enter the state hash.
The loader checks the slot limits and that the pending wait agrees with
the weapon and first slot timers. The flight and muzzle cue also record
the second firing point for presentation. Old profiles without these
fields keep firing on the weapon timer alone.

Current shared-force matches with positive weapon minimums save a sparse
table by unit kind (#1406). Primary, secondary, occupant and numbered weapon limits
are in leptons. Numbered slots use the same zero-based indices as
passenger modes. A non-empty table enters the state hash and stays
outside the legacy setup fingerprint. Loading an older match leaves
the table empty and keeps its previous range checks. Empty entries,
unsupported slot numbers and out-of-bounds distances fail validation.

Applied projectile damage has a different bound from raw weapon damage (#424).
The accepted raw damage limit is +/-2,147,483,647 and the accepted verse limit
is +/-1,000,000,000 millionths. Their product divided by one million permits
native in-flight damage through +/-2,147,483,647,000. Snapshot validation derives
that bound from the same constants, without clipping damage or changing flight
timing. Raw weapon and shot-origin damage keep their previous bounds; values
outside the derived applied-damage domain are still rejected.

New matches for #1806 save two more tables by kind. The prism table
holds the support weapon, modifier, maximum and delay for the tower type
named by `PrismType`. The overpower table holds the charged weapon of
each overpowerable building kind and the assault weapon of each charging
infantry kind. A non-empty table enters the state hash under its own tag
and stays outside the setup fingerprint. Older matches without either
table keep towers firing alone and coils on grid power, with every byte
and hash unchanged. Invalid weapons and support values fail validation.

New matches for #1835 save an optional `wind_up` delay on each defence gun
whose art sets `IsAnimDelayedFire=yes` and a positive `DelayedFireDelay`,
and an optional running `wind_up` (`target` and `remaining`) on an active
defence battery. Both fields are omitted when absent and hashed under their
own tags (`WINDUP01` and `WINDUP02`) only when present. Validation requires
a bounded gun delay, a remaining count in `1..=gun.wind_up`, a valid
target id, no concurrent reload, pending burst or turning aim, and
agreement with any explicit attack order. `setup_fingerprint_bytes` clears
defences and `Event::DefenceWindUp`, so running wind-ups never change the
setup key. Older saves omit both fields, keep identical bytes, hashes and
events, and stay without wind-up after a restart. Loading a save mid-wind-up
reconstructs the `SpecialAnim` playback clock from the saved elapsed wait
without extending the envelope. After a shot, the remaining frames use the
[version 15 presentation history](#post-shot-wind-up-1844).

New matches for #1814 save a `suicides` table recording per-kind suicide
weapon slots (including elite overrides and optional blast radius, edge
falloff and `affects_allies`) together with the `no_passive_acquire` kind
set. A unit executing a ground force-fire order stores
its target coordinates in `attack_ground`. Both fields are omitted when
unused, hashed under their own tags (`SUICID01` and `ATKGRND1`) only when
present, and cleared in `setup_fingerprint_bytes`. Validation rejects
`suicides` on legacy kernels, empty slot maps, invalid slot numbers,
out-of-range blast parameters, and any `attack_ground` on a unit that cannot
fire at the point or holds a conflicting `attack`, `guard` or
`pending_yard` order. Older saves omit both fields, keep identical bytes,
hashes and events, refuse `AttackGround`, and stay without suicide or
passive-acquire rules after a restart.

New matches for #1867 save `ground_fire` to allow ordinary ground attacks.
A travelling round to a fixed point saves its coordinates in `ground`
and uses object ID zero. The point is hashed and checked against the
saved map. A round aimed at a unit or building keeps its previous layout.
The option is outside the setup fingerprint and older saves omit it.
Restarting a saved match uses its saved ground-fire rules.

New matches for #964 save a `mind` table. It holds the controllers by kind
with their capacity and the armours they touch, the immune kinds, the steps
of the overload and the psychic waves. It also holds the live links by victim,
each with its controller, the first owner and the tick it began, and the ticks
since each overloaded controller was last hurt. A table with controllers
enters the state hash under `MINDCTL1` and stays outside the setup
fingerprint. A tower that takes minds marks its gun with `control`, hashed
under `GUNMINDS`. A soldier who deploys for a wave saves the wait as `hold`
and the ticks since the wave as `held`, hashed under `AREAWAVE`. Each field is
left out when it is empty. Validation refuses a link to somebody who is gone,
between two sides, to a neutral or to itself, one that began later than the
save, more victims than a controller can hold, and a wave the table does not
know. A save without the table keeps its bytes, hash and events, and a match
restarted from it goes on without mind control.

New matches for #1849 save a `demolitions` table. It holds the kinds that
plant, stick, disarm or refuse, the fuses, the blasts and the `BombSight=`
ranges, which are all resolved when the match starts. It also holds the
planters on their way by unit, the burning charges by building and the bombs
by carrier, each with its planter and the tick it goes off, the side of each
bomb, and any explosion still waiting for its turn. The table enters the state hash under
`DEMOLI01` and stays outside the setup fingerprint. Validation refuses an
order from somebody who is not walking to plant, a charge on a building that
cannot take one, a bomb whose carrier is gone, a planter who never planted or
carries the bomb himself, a fuse longer than the rules give, and an explosion
off the map or of a kind the table does not know. A save without the table keeps
its bytes, hash and events, and a match restarted from it goes on without
charges or bombs.

Version numbers stay 4, 5 and 6. Existing snapshots still load, including
legacy versions with absent provenance. A snapshot written after the retail
random tables replaced the single integer has a larger `rng` object, so its
bytes differ from a snapshot of the same match written before that.

MCV deployment (#693) persists the resulting yard as an ordinary owned
building with its footprint, health and factory role. The session resolves the
deployment order from the merged rules when it starts or loads. If the starting
setup has a supported MCV kind and no yard kind, it appends the faction yard
after computing the setup fingerprint. Earlier tags and setup keys remain
valid. Authored Allied and Soviet scenarios compare exact saves across
deployment and the first produced structure.
Newly saveable extreme flights require a reader with the wider validation
bound; older readers reject them. No existing file is migrated or rewritten.
Authored tests exercise signed extrema, post-launch restoration, delivered
damage/events, boundary rejection and ordinary baseline/final save equality.

The payload includes unit paths, targets, attack-move goals, cooldowns,
harvest clocks and cargo; buildings and terrain edits; projectiles;
per-owner credits and paid queue progress; AI build choices, scout and
attack clocks; id allocation, tick, RNG and queued output events.
The terrain hash cache is omitted and recomputed. Events are preserved
but, as before, do not participate in the authoritative state hash.

Owner credit balances accept 0 through 2,147,483,647. Harvester deliveries
and the computer's substitute refinery income use the same upper bound as
production refunds (#1832). A delivery clears the cargo, and its event
records the cargo value and the capped balance. An award that stays within
range retains its earlier result. The bound and fields in the save format
stay the same.

AI builds with a mobile `PROC` alternative store the unit kind tags by
prerequisite group index (#739). The optional field participates in the
state hash when present and is omitted from the setup fingerprint. Existing
saves omit this field and keep their building-only decisions and state hashes
when loaded. An older reader rejects a new save that uses the field.

In a new match a computer that plans base defences also stores `base_plan`
(#1813). It holds the choices with their values, the count, fudge and
surplus, the plant, the structures bought to unlock a defence, the worth of
each unit kind, the standing defences with their crews, recent losses, the
choice being saved for, when the present shortage of power began and how the
orders for guns and for other structures are going. It has its own state hash
tag. A save without it keeps its bytes and hash, builds no defences and stays
that way after a restart.

In a new match a computer that sends its idle miners to harvest also
stores `idle_miners: true` on its controller (#1826). The field is left
out when it is off, and it adds its own tag to the state hash only when
it is on. A save without it keeps its bytes and hash, sends no miner,
and stays that way after a restart. A computer needs the flag even when
it has no base defence plan.

Loading rejects a plan the computer could not have made. That covers a choice
that is not a defence its yard builds or that has no value against anything,
an empty or repeated list, a cell off the map, a standing defence with an
unused ID, and any wait longer than the plan sets.
It holds at most 100 planned and 128 standing defences, 32 choices, 16 losses
and 1,024 unit kinds, values up to 1,000,000 and a fudge up to 100.

In a new match each computer controller also stores `stuck_builds`, even when
it has no base defence plan (#1821). It records per-kind waiting and rest
lines (`next`, `stuck` and `given_up`) for ordinary structures that could not
be placed, serializes as an empty map when nothing is waiting or resting and
adds its own `STUCKBLD` tag to the state hash. A save without `stuck_builds`
keeps its bytes and hash, leaves recovery off and keeps it off after a
restart.

Loading rejects any `stuck_builds` entry for a kind the yard does not build,
an idle entry with neither `stuck` nor `given_up`, a future `stuck` tick, a
`given_up` count above 4, or a `next` tick beyond `tick + 300` while stuck or
`tick + 2,700 * given_up` while resting.

The simulation's `ai` payload stores `null`, one controller object, or
a two-element array for a local free-for-all (#695). The pair uses
ascending owner order, distinct computer owners and the human as the
common rival. The array length and both controller states enter the state
hash. Single-opponent snapshots keep the original object encoding, setup
key and state hash. Earlier readers reject the array. The app's match
envelope still describes two participants.

Version 5 adds a bounded sight table and two pairs of packed terrain
bitsets, one explored and one currently visible layer per player (#694).
Both layers and the sight table participate in the state hash. Shape and
padding checks use the validated terrain dimensions, and every visible cell
must also be explored. Version 1 through 4 saves validate with their
historical hash. On load into a sight-enabled session, they start tracking
from the loaded positions. Earlier scouting history is unavailable in those
files. The setup fingerprint excludes exploration, and sessions without
configured sight retain the version 4 payload.

New matches record `exploration.geometry` as `BuildingOrigin` (#1041,
#1042, #1043). The building's first cell determines its sight. The rule
also governs the final approach, occupation and neutral bunker discovery.
Saves with `Octagonal` keep single origins for mobile units and yards
only (#1033, #1037). A missing field selects circular sight and stays
absent on write. Both earlier rules retain the occupants' sight from
the whole footprint. Each rule keeps its own state hash even when the
visible cells coincide. Replacing terrain preserves the rule and the
setup fingerprint is unchanged. Older readers reject unknown rules.

Version 6 adds the optional `exploration.free_for_all` record for the third
viewpoint (#695). It stores the two computer owner IDs in ascending order
and the third pair of bitsets. The existing `players` array holds the human
and the first computer. Owner IDs must be distinct and exclude the human
and neutral. The new IDs and third layer participate in the state hash.
All three layers use the existing length, subset and padding checks.
Earlier two-viewpoint saves keep their original bytes, setup keys and state
hashes. The app envelope has no new participant field.

The compatibility fingerprint is FNV-1a over the starting sim snapshot
and the serialized sidebar definitions, kind table and prerequisite
groups. The app rebuilds that setup using the saved seed and supplied
map/rules. A mismatch is rejected before replacing the current match.
This checks effective gameplay configuration, not the install's absolute
path or every art/audio byte. The state hash catches payload corruption;
these fingerprints are consistency checks, not cryptographic signatures.
Display names and cameo pixels are excluded so localized labels or new
sidebar art do not invalidate an otherwise compatible match (#64).

Initial map structure health (#346) now preserves the full type maximum
instead of reducing current and maximum HP together. Full-health structures
with Strength in 1..=i32::MAX produce the same initial simulation bytes and
setup key as before. Damaged, zero/rounded-down or overfull health, and
nonpositive or oversized Strength, can intentionally change the initial state
and its setup key. Existing match saves whose setup key changes fail the normal compatibility check
before replacing the current session. Continue those matches with the older
engine; no migration silently repairs their maximum HP. Raw simulation saves
remain readable and retain their encoded current/maximum HP exactly. Match
and simulation schema versions are unchanged. Authored tests verify both
unaffected acceptance and affected rejection without mutating the session.

Initial map unit health (#349) now applies the previously ignored fraction for
vehicles, infantry and aircraft. Full-health supported map units and generated
starting units retain their existing setup state. Maps whose unit HP changes
intentionally get a different setup key; old match files for those maps fail
before replacing a live session. Continue them with a matching older engine.
Valid raw old simulation snapshots still retain their encoded HP exactly, with
no migration or schema change. Authored tests verify unaffected old-match
acceptance, affected rejection without mutation, and unchanged raw snapshots.

Initial map unit facing (#350) now supplies the normalized authored byte rather
than the previous unconditional 128. A setup whose units still start at 128
retains its old key. Other headings, including missing/malformed fields now
using zero, intentionally change the setup key. Affected old match saves reject
before replacing the current session; continue them with the matching older
engine. Valid old raw simulation snapshots retain their encoded heading, with
no schema change or migration. Authored checks verify unaffected acceptance,
affected rejection without mutation and exact new-session save/load.

Map-unit live composition (#351) adds only a reconstructed id/kind-to-house
presentation table to Session. It is absent from the match envelope, simulation
payload and setup fingerprint. Movement and restored state still refer to the
same stable ids; kind mismatches cannot inherit another source object's color.
Changing or clearing this table leaves exact match bytes and setup keys intact.
This presentation fix changes no schema or save compatibility policy.

The corrected American starting force (#124) changes effective gameplay
configuration from SMCV/HARV/HTNK to AMCV/CMIN/MTNK. Its kinds, health and
weapons produce a different setup key. Old mixed-force match saves are
rejected without changing the current match; continue them with a matching
older engine. Newly created Allied matches round-trip normally. The match
wrapper and simulation schema versions are unchanged by this setup change.

The raw-lepton projectile conversion (#122) changes stored weapon velocities
and the effective setup key. Old matches created with the extra 256 factor
are rejected by the match wrapper before replacing the session. The sim
schema remains 3: raw positions and velocities already carry their units,
and the tick-phase algorithm is unchanged. Standalone old sim snapshots
remain readable and retain their encoded velocities; they are not silently
rescaled. Newly created physical flights round-trip and continue with the
same positions, events and hash. Invisible projectiles now use the explicit
zero-speed instant path. Presentation observes the saved flight directly,
so rebuilding its sprite cache cannot advance or restart it.

Simulation version 2 adds optional weapon/shot provenance and `Impact` output
events. That simulation change did not change the match wrapper. Version-1 sim payloads are accepted
with unknown source metadata; their in-flight shots do not guess impact art.
New shots and flights retain provenance in version-2 snapshots. Setup keys use
the original version-1 projection without those visual fields, including unit,
queued-product, AI-build-profile and FreeUnit weapon metadata. This preserves
existing setup fingerprints while normal snapshots retain all new provenance. Visual metadata
does not enter the gameplay state hash.

An undrained projectile `Impact` event can also carry `flight_from`, the
raw fixed-point coordinates at the start of the final step (#1415).
The field is absent on instant hits and defaults to absent on older
events. This keeps the approach on the matching hit even when movements
for several shots precede the damage events.

Restored version-1 games use current corrected combat behavior: an already-fired
shell now survives shooter death (#119). A continuation involving that bug can
therefore differ from the older engine. The version-2 save marks the updated
schema; loading old payloads is supported, loading new saves in an old binary is
not.

Simulation version 3 distinguishes absent map coordinates with the `Absent`
ground tag (#105). Normal grid access, movement and placement treat those
slots as missing cells. They retain no overlays, resources or building state.
The support pattern participates in both terrain hashes and setup fingerprints.
Old match saves built from the permissive sparse rectangle fail the setup
compatibility check without replacing the current session. Use a matching
older engine to continue those matches; their old grid is not silently upgraded.
Version-1/2 simulation payloads remain readable, and unchanged fully populated
setups retain their existing compatibility key. New saves require an engine
that reads version 3.

## Loading and writing

Readers reject unsupported versions before parsing the payload. The app
rejects regular files larger than 64 MiB plus 4403 bytes of match metadata
using the opened handle's size before buffering (#859). The chunked reader
still stops at that limit plus one sentinel byte if a file grows. JSON
vectors grow from actual elements, never header counts. After decoding,
checked terrain dimensions must equal the actual cell count and fit the
u16 coordinate domain. Entity ids must be ordered and unique with a valid
next id; footprints, health, weapon multipliers, coordinates, production
progress and payments are checked before the sim is exposed. Unknown
struct fields and malformed enum tags fail. Bump the format version when
the state schema or tick semantics change. Versions 1 through 3 are readable;
the older provenance fields default as above. Sparse-grid setup changes are
checked separately by the match wrapper. Unsupported versions are rejected.

The menu worker checks Cancel before opening a saved match and between
64 KiB reads (#762). It discards the partial read without publishing save
metadata. After terrain reconstruction, the menu decoder also checks Cancel
as it consumes each 64 KiB of simulation JSON (#769). It drops the partial
simulation and an uninterrupted retry restores the exact original bytes.
The menu and direct CLI decoders share the same header checks, payload limits
and post-decode validation. Direct CLI loads still decode from the byte slice.

The app writes and syncs an exclusively created sibling temporary file before
publishing it. Its short ASCII basename is
`.openyr-save.<pid>.<process counter>.pending`, independent of the target's
basename (#257). Valid long ASCII/Unicode names and non-UTF-8 Linux names do not
expand during temporary-file creation. The process counter is app-side I/O
bookkeeping, not simulation state or RNG.

Up to 32 candidate names are tried per write. Occupied files, directories and
symlinks are left untouched; the destination's own basename is also skipped.
Other creation errors fail immediately. Confirmed overwrites, quicksaves and
explicit CLI saves publish by same-directory rename. A new named save uses a
same-directory hard link so an occupied destination, including a dangling
symlink, prevents publication (#551). After linking, the app removes the
temporary name. Filesystems without hard-link support report a save error.
Write, sync and publication failures attempt to remove only the newly
created temporary path. Existing pending files are left untouched. The on-disk
format and directory sync policy are unchanged. Asset-independent storage tests
cover long names, candidate collisions, symlinks, failed replacement cleanup
and concurrent creation at the same name.
The non-UTF-8 filename case runs on Linux: macOS CI rejected the fixture's
initial file creation with EILSEQ, before the storage function ran. That is a
filesystem limitation, not a bypass of the ASCII/Unicode replacement checks.
An encoding/write failure leaves the old save intact.
Failed loads leave the running match intact. A successful live load
discards pending UI orders and rebuilds animation/audio state. Music
restarts. The camera and selection reset. Version 9 can resume recent
visual effects at their saved age.

`--ticks` and `--frames` use absolute sim ticks, including after loading.
The headless demo queues units and power at tick 2 and a refinery at tick
1200, sends attacks every 450 ticks, and derives its placement ghost
phases from the absolute tick. Future commands therefore agree across a
split run. `--passive` disables demo orders. A capture may include the
loaded tick itself without stepping. The army highlight remains visible.
Only a new recording without `--load` plays an initial selection response
(#1208). Setup finishes at tick 1.
Headless exports reject ticks earlier than the session start before creating
the output directory or opening capture files.

## Evidence

`eb1_saved_match_resumes_to_the_same_win` restores retail EB1 at ticks
100, 500, 900, 1350 and 3000, compares hashes at every intervening tick,
and reaches Won. It exercises active AI, harvesting, production, combat
and structure placement, and checks that invalid version, compatibility
and state hashes do not alter the existing match. Sim tests also cover
private path/attack/harvest state, RNG continuation, queued events,
hostile terrain dimensions and truncated headers.

Saves and proof captures contain derived retail data. Do not commit them.

## Gathering after delivery

A miner carrying a load to the refinery or unloading it can store a
`resume_ore` cell (#1584). The saved cell must be on the map. The deposit
can run out before unloading finishes, so the gathering loop checks it
again after delivery. Stop or a replacement movement order clears the
choice and keeps the cargo (#1585).

A computer can also set this cell when it orders an idle miner to a chosen
deposit (#1826). Saves accept the same bounded field while the miner is
approaching ore or loading, including before the first bail (#1840).
Returning or unloading still requires cargo. An idle miner cannot carry
this field. When ore exhaustion or refinery loss ends the trip, the
gathering loop clears the choice. The save layout and hash are unchanged.

Before #1840 a miner that went idle this way kept the choice, so the match
could not be saved, and it returned to that cell once it was sent out again.
An older match that gets there now plays on a little differently, because the
miner picks the nearest ore instead. With reachable ore (#1830) a computer
names no cell, and only an order to a miner with a load sets the field.

The cell contributes to the state hash only when present. Saves without a
queued deposit omit the field. Older readers can reject a save containing
the new field.

New matches set `nearest_refinery` inside `vehicle_turn_rates` with its
own state hash tag and carry it through Restart (#1789). While a loaded
ordinary harvester is returning or unloading in such a match, it stores
the chosen building ID in `refinery` and omits it once unset. Loading
checks that the flag is enabled, the unit is a loaded non-slave harvester
returning or unloading, the target is a live refinery of the same owner,
and an unloading harvester stands beside that refinery's footprint. Older
saves omit both fields, keep the first-built refinery choice and re-encode
byte for byte.

## Unit ranks

New matches save a `veterancy` table with the ratio, the highest level,
the value of each unit kind, the kinds that can be promoted and the kinds
that pay their killer nothing (#1785).
Each unit and building stores the credits it has earned in `experience`,
which is omitted at zero. The rank is worked out from the two and is not
stored. The table and each non-zero total have their own state hash tags.

Loading requires a ratio above zero and no higher than 1000, one or two
levels, positive values and a value for every kind in the other two lists.
A unit's total cannot be negative or exceed what its highest rank needs,
whether it is on the ground, in a building or in a transport. A building
can hold the total of the vehicle that deployed there, so it is checked
against the highest limit in the table. A shot in flight pays the shooter
recorded in its hashed `owner`.

Restart keeps the table the match was saved with. Older saves omit it,
count no kills and re-encode byte for byte with the same state hash. Older
builds can reject a save containing the table.

New matches add a `bonuses` object to the table. It holds the four rank
factors, the healing interval in ticks and, for each kind that lists an
ability, one bit mask for a veteran and one for an elite. Bits 1, 2, 4, 8
and 16 are `FIREPOWER`, `STRONGER`, `FASTER`, `ROF` and `SELF_HEAL`. It has
its own state hash tag. Loading requires each factor to be above zero and
no higher than 1000, every kind to be one that can be promoted, and the
elite mask to be non-zero, known and to include the veteran one.

Nothing else is stored for a bonus. Checks on a firing unit allow for it.

- A pending burst or missile requires the cooldown to match the weapon's
  own interval or the one its present rank gives. A unit promoted between
  two rounds is still waiting out the first.
- An area profile with 128 added to its slot has the damage of a rank with
  `FIREPOWER`. The slot saved with a round in the air names the profile it
  was fired with. Every profile of a kind that can gain `FIREPOWER` has such
  a partner, with the same radius, falloff and layer. No other kind may.
- A missile in the air must have the launcher's own damage or the damage
  with `FIREPOWER`, and the area profile that goes with it.

A save from before the bonuses omits the object. Its units keep their
markers, no number changes, and it re-encodes byte for byte with the same
state hash. Restart keeps it that way.

New matches in which some kind has an elite weapon also save an `elites`
object beside the rank table. `weapons` maps each such kind to the weapon it
holds in every slot it can fire from, with 64 for the first weapon, 65 for
the second, 66 for a window and the numbered slots from zero. `tables` holds
the launchers, minimum ranges, bursts, target rules and area profiles of
those weapons in the same form as the ordinary ones, and leaves out the
empty ones. The object has its own state hash tag.

Loading requires each kind to be one that can become elite, a weapon that
its slot can fire, no table for any other kind and the usual limits inside
each table. Some state can only come from an elite.

- An area round adds 256 to its slot number to name a profile of an elite
  weapon. A guided missile records `elite` when an elite launched it. Both
  require a weapon of that kind and a shooter who is an elite now, or who
  has gone.
- A pending burst or missile can belong to any rank up to the present one,
  because a unit promoted between two rounds is still waiting out the first.
- The visible cues and launches described below record `elite` as well.

A save from before elite weapons omits the object. Its elites keep their
ordinary weapons, and it re-encodes byte for byte with the same state hash.
Restart keeps it that way. Older builds can reject a save containing it.

New matches that include elite missile payloads set `missiles: true` on the
`elites` object and add their entries to its weapon and table maps (#1803).
The flag is omitted when false and hashed when present. A save from before
it omits the flag, keeps every byte and hash, and fires ordinary missiles
even if it already has elite weapon entries. Restart keeps that choice.
Saving and loading refuse an elite weapon that launches a missile without
its entry in the elite launchers, because the elite would fire the trigger
instead, a shot for one damage. A type may trade its missile for a gun as an
elite, or gain one, so no other difference between the two tables is refused.

## Support buildings

New matches store a support table with the purifier bonus, factory
plant shares, cloning, grinder and bio reactor kinds, the `Soylent`
values, pending entry orders, the infantry inside each reactor and,
for those who came in under mind control, the side they go back to.
The table is left out of the save while it is empty, is in the state
hash only when it is present, with its own hash tags, and is checked
on loading. The setup fingerprint clears it, so a match restarted
from an older save keeps its old behaviour and bytes. Entry orders
and reactor occupants follow the same one-place rule as garrisons. A
unit appears once, on the ground or inside a reactor. A side to go
back to needs a soldier inside who belongs to another side.

## Building occupants

New skirmishes with eligible structures store a per-kind garrison table,
pending unit-to-building orders and the units inside each building. A unit
appears once, either on the ground or inside a host. The state hash includes
the table, approaches and occupants in deterministic order. Loading checks
the kind table against the match setup and rejects duplicate IDs, missing
hosts and occupants beyond capacity. Several people can approach the
last open place at a civilian office (#1124). When the office fills,
the remaining walkers keep their ground paths and lose the entry order.
Bunkers and matches without field timing or infantry routes count
approaches against capacity. Evacuation restores
survivors with their original IDs in ground-unit order. A blocked exit
can leave no survivors. Loading a save taken before the order reproduces
the same losses, positions and state hash. In matches with field timing,
voluntary exits and exits from damaged offices use each person's existing
route and destination. Saving on the damage tick preserves everyone
waiting in the opening. Saving during the walk preserves the turn past
a wall and the wait for a shared tile. Earlier saves without the table
retain their old rules and hashes. Start a new skirmish to use building
entry.

The normal red health threshold is implicit. A different `condition_red`
is stored in millionths and included in the state hash. Restore checks
that it agrees with the current rules. Earlier tables used `Building`
for bunkers too. Match restore upgrades those tags only if the saved table
has no bunker tags and every kind and capacity otherwise agrees. An
upgraded table changes the state hash.

Where firing is available, the garrison table records eligible host
kinds, each infantry kind's resolved attack and the firing rate in
millionths (`rof_multiplier`). Each active host keeps its next slot,
remaining reload time and optional target. The state hash covers
these in host and kind order. Emptying a building removes its clock.

Match restore checks the saved hash before installing current rules
for a save with entry but no firing table. Older tables without a rate
stored a delay multiplied by the rate and truncated to whole ticks.
Restore reconstructs that table from the current setup and requires an
exact match before upgrading it (#1205). Any running countdown finishes
as saved. The next shot starts a [new interval](rules.md#occupied-building-reload-1205).
Both upgrades change the next state hash.

One-shot sounds resume on the next shot. A window flash already in
progress can survive a version 9 reload.

## Infantry history

A soldier that stops on tick 5 reaches the first idle gesture on tick 95.
Starting the wait again on reload shifts the gesture. The session samples
positions and shot counts at simulation ticks. It retains only the last
change between moving and standing, the current movement flag and the
last observed shot. It rebuilds visibility and interpolation from the
loaded positions, so the first redraw does not blend from an old match.

When these facts cannot be recovered from the starting roster, the match
writer uses version 6. The common 37 bytes are followed by these fields.
All integers are little endian.

| Offset | Size | Field |
| --- | --- | --- |
| 37 | 1 | Profile 1 through 5 for the original map, options and participant layout |
| 38 | 4 | Nonzero byte length N of the infantry records |
| 42 | N | Records ordered by increasing unit ID |
| 42+N | Remainder | Profile-specific fields normally at offset 37, then the unchanged simulation |

Each record is 21 bytes. The unit ID is a u32, movement is one byte
(0 or 1), and the last transition and last shot are u64 match ticks.
Shot zero means no observed shot. Length must be a multiple of 21 and
fit inside the input. Restore rejects invalid flags, unknown or duplicate
IDs, non-foot units, impossible timestamps and shots from units with no
shots recorded. It checks the history before replacing the current match.

When neither history has records the writer keeps the older layout. Older
readers cannot load version 6. For saves without history the initial
infantry use setup tick 1. Later arrivals start at the load tick.
An old save cannot recover a prior stop or shot that it never recorded.
The simulation never reads these records. Interpolation fractions,
previous positions and visibility are absent from the file.

## Construction history

While a building is going up, the match writer uses version 7. It keeps
the version 6 profile byte and infantry block, allowing an empty infantry
block. At offset `42 + N` a little-endian `u32` gives the byte length of
the construction block. A nonzero multiple of 12 follows, with one
`(building ID: u32, placement tick: u64)` pair per active building in
ascending ID order. The original profile fields follow the last pair.

The reader checks each ID against live buildings placed after setup and
each age against the current art and rules before replacing the match.
Packing, removal and completion drop the record. Versions 1 through 6
load with all existing buildings complete. The simulation payload and
state hash are unchanged.

## Engineer orders

A match with engineers stores eligible type tags, building capabilities,
the intended action and original owner for each pending order, and the
remaining ticks for periodic income. The state hash includes these tables.
Loading checks the saved rules against the reconstructed match and rejects
missing targets, conflicting entry orders and invalid countdowns.

A match with support sites also stores each recovery interval and
amount, the granting building types and the eligible unit types.
The simulation hashes these in sorted order. The saved tick determines
the next recovery step. A save predating recovery can acquire the
table after hash verification if its other engineer rules agree.
A populated table must match the current rules exactly.

The additional sidebar slot can shift later numeric type tags. When loading
an earlier match from disk, setup can rebuild the earlier catalogue without
that slot. It must reproduce the saved setup key before restoring entities.
An old save with the same tags can take the new rules after its state hash
has been verified. The wrapper version is unchanged.

## Ground transports

A match with ground carriers and eligible infantry saves their size and
capacity tables. A boarding order records the carrier ID and its last
cell. Each carrier stores the units aboard in arrival order. Their IDs
share the same namespace as active units and building occupants.
The state hash includes the rules, orders and passengers. Unloading
takes the last unit in the stored arrival list first (#1151).
When an earlier save is opened, passengers already on the field
finish their saved walks. Those still aboard exit in reverse arrival order.

Transport appearance tests compare complete frames at a shared presentation
timestamp before and after each reload (#1167). The live order notice expires
on its own clock and is independent of saved passenger state.

During an unload, `unloading` holds the IDs of carriers waiting to release
another passenger. A walker records the carrier ID in `exit_from` and
reserves a cell in `landing`. Only one passenger can be stepping out of
each carrier. The ID records where the walk began. The walker can finish
that step after a stop order or the loss of its carrier. The new fields
contribute to the hash only when present and are omitted when idle.

[Destruction](rules.md#passenger-survival) clears the carrier's passenger
list, pending entries and release timers in one tick (#1233). Survivors
use their existing unit records on the field. No new save fields are
needed. Tests reload a shot in flight and the field after impact.

A carrier can still be turning when its last passenger steps outside.
The optional `exit_turns` set keeps the original rear active through
the tick that finishes the turn (#1203). The next release uses the
[new heading](rules.md#passenger-order-and-direction). Each turn
requires a stationary carrier with a heading above 0 and at most 32.
A turn before the release point needs an active unload.

Earlier saves kept a completed turn at heading 32 until the last
release. Loading accepts that marker only during an active unload.
The next tick clears it without moving a walker or resetting the wait.
The passenger's movement target holds its exact second step, including
the place within a shared tile.

The transport table holds the [interval between exits](rules.md#passenger-exit-timing)
in `release_ticks`. This positive tick count contributes to the state
hash and must match the reconstructed rules. A table without an interval
can acquire one after hash verification if the sizes and capacities agree.

The optional `release_wait` map records the remaining ticks for each
unloading carrier with field timing. A positive wait may run up to the
configured interval or 19 ticks, whichever is longer. This lets a wait
from an earlier save finish before the next interval uses the map rate.
A movement order or carrier loss cancels that wait. Stop leaves an active
unload, its turn and countdown intact (#1152). The set and map
contribute to the state hash only when present. An earlier save with
neither field has no pending turn or wait. A walker without a target
still finishes on its reserved tile. Future releases use the new
[landing search](rules.md#landing-groups).

A boarding order may carry `waiting: true` when the remaining space is
promised to someone else (#1137). Only waiting orders add the extra
hash tag. Older orders omit the flag and keep their reservation. Earlier
movement profiles reject waiting orders.

When the vehicle changes cells but remains within boarding range,
the waiting walker stays in place. Its order records the new carrier
cell on that tick so a reload preserves both the seat and the queue
(#1600).

Loading counts passengers and reserved walkers against capacity. Each
waiting walker must fit the carrier's size limit and the space still
empty on board. Loading also checks the live carrier and rejects
duplicate IDs, competing entry orders and stale destinations. The session compares the table with the active rules.
Saves without the table acquire it after the saved hash matches. The
setup fingerprint and wrapper version stay unchanged.

## Held production

Simulation version 4 adds optional `held: true` on a suspended build order.
False flags are omitted, preserving the legacy setup fingerprint bytes.
Versions 1-3 load absent flags as false. The flag is a JSON boolean;
non-boolean values and held completed orders fail validation. The match
wrapper version and setup compatibility key are unchanged.

A held order retains paid credits and fixed-point progress. Saving/loading
cannot resume it; explicit resume or cancellation is required. Hashing adds
a tagged owner/queue-index suffix only when a held order exists, preserving
historical hashes for matches that never hold production. Simulation tests
compare uninterrupted and reloaded ticks, events, refunds and rollout.

## Construction yard orders (#1016)

`Defence` follows `Vehicle`, `Infantry` and `Building` in the simulation's
factory list. Existing hash values keep their queue numbers. A yard can
have one `Building` order and one `Defence` order. Both require a building
product. The reader rejects two orders in the same yard queue.

The setup fingerprint records the physical yard as `Building` for either
queue. After verifying the original state hash, the app uses the matched
player catalogue to move a legacy `Building` order for a Defences slot to
`Defence`. It retains the slot, payment, progress and hold flag. A subsequent
save records the new queue and hash. Older builds cannot read a payload
containing the `Defence` variant.

## Credit counter (#1013)

The writer keeps the earlier envelope whenever the balance and match tick
reproduce the displayed digits. This includes an ordinary mobile opening
and a settled balance after the opening. Older saves reconstruct the
opening count from the saved balance and tick for mobile skirmishes and
start with the full balance in prebuilt sessions.

Version 8 stores an in-progress counter when those fields are insufficient.
It keeps the version 7 layout, permits an empty construction block and adds
one nonnegative little-endian `i64` after that block, before the profile
fields. The reader rejects a truncated or negative count. The simulation
payload and hash still use the actual balance. Earlier builds cannot open
a version 8 save.

## Visible effects (#1091)

Version 9 keeps the version 8 layout and inserts a little-endian u16 byte
length and that many UTF-8 JSON bytes after the displayed credits. In version 9 the
profile follows the JSON. The overall file limit is unchanged. With no
recent cues or active shell offsets the writer selects the earliest
applicable format.
Versions 1 through 8 load with an empty effect history. Older builds
cannot read version 9.

With no shell offsets the payload remains an array of 1 to 256 cues.
While untrailed rounds retain firing points (#1417), the payload is
an object with a `cues` array (possibly empty) and a `shells` array of
1 to 128 pairs. Each pair stores a zero-based index into the simulation's
ordered projectile list and a launch tuple (kind, facing, weapon mode,
secondary flag, follow-up flag, distance travelled in leptons and
optional launch elevation). A tilted mount uses the compact form below.
The indices must increase and resolve to distinct ordinary rounds.
The reader checks the slot combination and distance, then drops entries
that are out of sight or no longer match the installed firing point.
Only active offsets use this layout. Older readers cannot load it.
The effect block still fits its u16 limit with both arrays full.

Cues appear in tick order. Each has an emission
tick (`born`), fixed-point position (`x`, `y`) and one `source` variant.

| Variant | Fields |
| --- | --- |
| `Window` | Host ID, occupant kind, window slot and `elite` for a shot from an elite weapon (#1785) |
| `Unit` | Unit kind, facing, optional carrier weapon mode, site, secondary and follow-up flags, optional tilt at emission and `elite` (#1785) |
| `VehicleDestroyed` | Last visible vehicle kind (version 13, #1223) |
| `Impact` | Target ID, weapon key and positive damage |
| `BuildingDestroyed` | Building ID, kind, foundation cell and size, visible sample mask (version 14, #1225) |
| `InfantryDeath` | Victim kind, owner, facing and lethal weapon key (version 14, #1226) |

Records must be less than 120 ticks old. The reader checks the byte range
before decoding, then checks the order, ages, coordinates, type indices,
IDs and surviving host centres and slots before replacing the session.
The simulation payload and state hash are unchanged. See
[effects.md](effects.md#resuming-visible-effects) for playback limits.

## Powered building clocks (#1095)

Version 10 follows version 9 through the effects block, which may now
have zero length. Before the profile, a little-endian u32 byte length
introduces a nonempty list of 12-byte records in increasing building ID
order. Each contains the ID (u32) and elapsed powered ticks (u64), both
little-endian. The reader checks the block fits the remaining input,
the record count fits the live building count and each ID has a powered
loop in the current setup. Elapsed ticks must be positive and below the
match tick. A bad record leaves the running match unchanged.

Only clocks that cannot be reconstructed need a record. Buildings with
uninterrupted power use the match tick. A building still waiting for its
first powered step starts at zero. Versions 1 through 9 use these same
defaults. They cannot recover an earlier outage. Removing the last
delayed building lets the writer choose the earlier layout again. Older
builds cannot open version 10. The simulation payload and hash are
unchanged.

## Sound choices (#1206)

Version 11 follows version 10 through the powered clock block, which
may now be empty. A little-endian u16 gives the number of sound history
bytes before the profile. The first 16 bytes hold the current pitch and
sample generator states in that order, each a little-endian u64. Neither
generator affects the simulation or its hash.

The remaining bytes hold ordered sound cursors. Each record starts with
a little-endian u16 key length and a little-endian u32 position, followed
by the key in UTF-8. The key is the event name with ASCII letters in
uppercase. Attack and decay groups have their own keys. Keys must be
nonempty and strictly increasing. The position is one past the last
playable index and must be positive. The bank takes it modulo the current
list length before searching for the next playable sample.

The writer keeps the earlier format until a sound changes this state.
Versions 1 through 10 start with fresh generators and empty cursors.
Saving without an audio device keeps the loaded choices. The mixer and
in-flight audio are not saved. Music restarts. Rebuilding a moving
unit's loop can select a new sustained clip but leaves the next sound
choice and pitch intact.

## Yard placement clocks (#1210)

Version 12 follows version 11 through the sound block. A zero sound
length selects the initial sound state in version 12. A little-endian
u32 then gives the nonzero byte length of the placement records before
the profile. Each record holds the yard ID (u32) and the tick when it
placed a structure (u64), both little-endian.

IDs must increase strictly and resolve to live yards with a playing
clip at the saved health and tick. Starts before tick 2, future ticks,
expired clips, partial records and counts above the building count
are rejected. A yard can predate the first player order.

An accepted queue placement records the production host in the
optional `yard_id` field of the placement event. The session consumes
that event once. Reloading restores the clock directly without issuing
another order. Versions 1 to 11 start without a placement clock. When
the last crane stops, the writer returns to the earliest format that
can store the remaining state.

## Particle history (#1219, #1220)

Version 13 follows version 12 through the yard clocks. That block may
now have zero length. Before the profile, a little-endian u16 byte
length introduces the UTF-8 JSON pair `[puffs, segments]`. A zero length
is valid only when a vehicle destruction cue needs version 13 on its
own. Versions 1 through 12 load with empty particle lists.

| List | Record | Limit |
| --- | --- | --- |
| Puffs | `[born, emitter_id, unit_kind, [x, y]]` | 128 |
| Segments | `[born, weapon_key, [from_x, from_y], [to_x, to_y]]` | 512 |

When the firing unit is known, the first segment field is a pair
`[tick_delta, shooter_id]` (#1413). The first delta starts from tick zero.
Each later delta counts from the preceding record's birth tick, including
records the reader skips. A single number still gives an absolute tick
for an older segment with no shooter ID. The ID must have been allocated
but the launcher can be gone. A line fades within 255 ticks, so after
the first record each delta fits in one byte. Older readers that expect
a single number cannot read the pair.

A segment at the start of a visible line can have a fifth field
`[kind, facing, mode, secondary, follow_up, travelled]` (#1411). The
distance is the length in leptons of the path already removed. At most
128 segments carry this field. This keeps all three particle lists
within the u16 byte limit even at their caps. The reader checks the
kind, slot combination and distance, then resolves the firing point
from the current art. Earlier four-field segments can still use a
matching firing cue. Earlier readers may reject the longer record.

For both shells and line segments a level launch can append a seventh
field for a nonzero elevation in leptons. Missing elevation means zero.
A tilted launch (#1579) uses
`[kind, facing, mode, flags, travelled, elevation, [x, y]]`.
Bit 0 selects the secondary weapon and bit 1 marks a follow-up shot. Bit 2
marks a shot from an elite weapon (#1785), which uses this form even when
it is level. The simulation must have elite weapons to accept the bit.
Combining the flags leaves room for both signed angles within the
existing byte limit. The reader rejects other bits, elevations above
65536 and a lean of more than 127.7 in total, which is 127 and the rounding
of two axes. The pair gives map-axis
lean in 1/256 radians at release, from the slope and from blasts (#1911).
A unit cue omits `tilt` when level. Older readers can reject saves
containing a tilted launch or cue.

Coordinates are raw fixed-point values. Birth ticks must be positive,
in order and no later than the saved tick. Puff IDs increase within a
tick. A destroyed emitter can still have smoke, so its ID must have
been allocated but need not be live. The reader rejects invalid indices,
coordinates, stationary segments and excessive counts before replacing
the session. It resolves styles from the current rules and art, dropping
missing, expired or hidden effects. No sprite data enters the save.

Vehicle impacts (#1393, #1409) add an optional third list to the
particle block. Each of up to 64 records holds the tick, vehicle ID,
weapon key and two swing components. A non-zero starting angle adds
a `lean` pair. A missing pair means the vehicle started level.
Components are in 1/256 radians and each is bounded by 64 in magnitude.
A record with no lean and no swing is invalid. Vehicle IDs must increase.
The smallest contributing weapon key identifies a same-tick combination.
The reader drops expired motion, hidden or ineligible vehicles and
unknown sources. Saves with no active impacts retain the two-list
representation. Readers predating #1393 cannot read the third list.

## Destroyed buildings and infantry (#1225, #1226)

Version 14 keeps the version 13 layout and extends the visible cue list.
A match uses this version only while at least one building destruction
or infantry death cue is retained. Its particle block can have zero
length. The loader rejects a newer cue in an older envelope. Older files
still load without the missing history.

One building record covers the whole lost foundation. Its `site` contains
`id`, `kind` and `foundation` with `cell` and `size` pairs. Its centre must
match the saved position. The building ID must have been allocated, gone
from the map and recorded at most once. Width and height must be positive
and the last cell must fit the coordinate range and terrain. The u64
`seen` mask uses one bit per sample in row order, starting at the low bit.
A footprint with more than 64 cells uses 64 evenly spaced samples. An
empty mask or a bit beyond the last sample is invalid.

An infantry record keeps `kind`, `owner`, `facing` and `weapon` at the
fatal hit. The renderer resolves the sequence and its lifetime from the
installed data. No victim, building, animation frames or audio are added
to the simulation. See [playback](effects.md#resuming-visible-effects).

## Post-shot wind-up (#1844)

Version 15 writes a little-endian u32 byte length and a nonempty list
of 12-byte records after the particle block. Each record has a u32
building ID and a u64 animation start tick. IDs must be unique and
ascending. The loader bounds the record count by the number of live
buildings and checks that each building has delayed fire enabled, has
no shot pending, and still has frames to play after the configured
firing delay. These clocks affect drawing only. Loading one does not
emit a new shot or replay the wind-up sound.

A save without a still-playing post-shot clip uses its previous format.
Versions 1 through 14 load as before. In particular, a save from an
earlier build made after the shot has no record of the remaining frames.

## Primary production buildings (#1004)

Each economy can store a `primary` map. A missing key uses the oldest
live building with that role. An ID names the chosen building. A null
value keeps the label vacant after losing that building while another
one remains. Losing the last building removes the key. The structure
and defence queues share the `Building` key.

Loading checks that the owner still has a matching building and that any
stored ID belongs to that owner and role. The state hash includes entries
in factory order. An empty map contributes no bytes to the save or hash,
so earlier saves keep the existing default. Selection stays local to the
current view. Selecting a building again after loading reveals its status.

## Force Shield (#687)

A new match stores a `force_shield` table when a kind grants a superweapon
whose `Type=` is `ForceShield` and the radius, duration, blackout and
recharge values are present. The table holds those rules, each owner's
charge and blackout, and the remaining ticks on each shielded building.
An empty table is omitted, so a save from before this change keeps the
same bytes and hash. Loading rejects a charge without a living lab, a
timer past its rules length, and a shield on a missing building. Restart
keeps the table the save already had.

## Device clocks (#687)

The optional `powers` table distinguishes older matches from new matches
with Superweapons on or off, even before construction. It records disabled
building kinds and one clock definition per supported type. Each definition
holds its provider kinds, recharge ticks, power and public timer flags and
positive elapsed ticks by owner. Loading rejects duplicate provider
assignments, a second shield clock, invalid durations and charge without a
standing provider. The app also checks every provider and disabled kind
against the roster. The hash includes these fields under `POWERS01`. The
setup projection drops the table. A restart keeps the saved switch and
leaves the table absent for older games. `FSHLD001` is unchanged.

The survey radius is required with a reveal clock and bounded by the
sight limit. The existing sight layers store the survey result. Firing
cues last one step and are excluded from saves and hashes.

A curtain clock requires a validated square radius and positive duration.
`CURTAIN1` covers these settings and the non-empty protection timers by
object ID. Only live buildings and ground vehicles can hold protection.
Losing the device leaves the timers running. Reload keeps the remaining
ticks and omits presentation cues.

## Build limits (#1815)

A new match stores a `build_limits` table after the setup fingerprint when
any kind in the match has `BuildLimit=`. The table holds the clamped limit
per kind and, for negative limits, the non-zero match completion count per
kind. An empty table is omitted from saves and hashes (`BLDLMT01` and
`BLDCNT01`), so older saves keep the same bytes, state hash, and setup key,
keep any multiple standing copies, and stay without limits across restarts.
Loading rejects build limits on legacy-kernel saves, `i32::MIN` limits,
completion counts without matching negative limits, zero or over-cap
completion counts, queued orders for zero-limit kinds, and queued plus
completed counts past a negative limit. Positive limits may exceed their cap
on load because captures and map setup are allowed past the limit. Restart
keeps whether the loaded save enforced build limits.

## Omni crushing (#1792)

The optional `omni` field in `crushing` records the resolved omni crusher
and target kind sets. Its hash tag is separate from ordinary infantry
crushing. When the field is absent, saves retain their previous movement,
state hashes and encoding. `Crushed` events from vehicles may carry a
`vehicle_crusher` kind for audio. Infantry events omit the field.

## Vision structures (#1848)

New matches add an optional `vision` record inside `exploration` when the
match roster contains any building with `SpySat=yes`, `GapGenerator=yes`
with a valid `GapRadiusInCells` in `1..=127`, or `PsychicDetectionRadius` in
`1..=127`. The record holds a strictly kind-ordered list of `sources`
(`kind`, `powered`, `satellite`, `gap`, `sensor`) and the `online` bitmask
of viewpoints currently holding an active satellite.

When `vision` is absent, older saves keep their original bytes, state hash
and setup key, and restarting from them leaves vision disabled. When
present, `vision` is hashed under tag `VISION01` and excluded from the setup
fingerprint with the rest of `exploration`. Loading rejects `vision` on
legacy-kernel saves, empty or unsorted or duplicate source lists, kinds past
the sight table or session roster, sources with no active capability, a
`powered` flag on a source with neither gap nor sensor radius, radii above
127, and an `online` bitmask that does not match the standing satellite
controllers. Restart keeps whether the loaded save configured vision.

## Shipyards and naval targeting (#1850)

`BuildingSpec` adds an optional `water_bound` flag (default `false`, omitted
when false, hashed under tag `WATERBLD` when true). `Role::Shipyard` and
`Factory::Naval` are appended after prior enum variants so existing ordinals
stay unchanged. `Factory::Naval` orders must carry `Product::Unit`, and
shipyard rally points validate water passability for `Loco::Ship`.

New matches store an optional `naval` table (`NavalRules`, keyed by kind in
`BTreeMap` order) after the setup fingerprint. Each entry stores `naval`,
`underwater`, `organic`, `unnatural`, `hover`, `naval_targeting` (0..=6),
`land_targeting` (0..=2) and an optional direct-fire `secondary` weapon.
When the table is empty it is omitted from saves and hashes, preserving
bytes, state hash, setup key and unrestricted targeting on older saves. When
present, `naval` is hashed under tag `NAVALRU1` and cleared in
`setup_fingerprint_bytes`. Loading rejects empty default profiles,
`naval_targeting` above 6, `land_targeting` above 2, secondary weapons on
profiles that cannot request a secondary, and invalid weapon fields. Restart
keeps whether the loaded save configured naval targeting.

New matches at roster 9 also store an optional `fleet` table after the setup
fingerprint: `under_way`, the kinds of ship that fire while they sail,
`at_cell`, the kinds of ship whose first weapon launches missiles, which then
go to the cell of their target, and `spaced`, which puts 20 ticks between two
missiles of a volley. The table is omitted when all are empty, so older saves
keep their bytes, state hash, setup key and behaviour. It is hashed under tag
`FLEET001` and cleared in `setup_fingerprint_bytes`. A kind in `at_cell` needs
a launcher and cannot be in `under_way`. A burst of a sailing ship has no
order that names its target, so loading accepts one only for the kinds in
`under_way` and only while the ship is going somewhere. Restart keeps whether
the loaded save had these three fields.

The same table lists under `rockets` every other launcher whose missiles go to
the cell of their target, such as the V3 and the Boomer (#1900). It is omitted
when empty, so matches from before keep their bytes, hash and behaviour. It is
hashed under tag `ROCKETAT` and cleared with the table. A kind in it needs a
launcher and cannot be in `at_cell`. Restart keeps whether the loaded save had
it.

## Diving submarines and the Dolphin (#1850)

New matches with a cloakable boat store a `diving` table after the naval
table: `delay` in ticks, `boats` (kind to ticks per dive), `sights`
(`SensorsSight=` by kind), `sensing` (kinds with `Sensors=yes`) and `quiet`
(weapons with `DecloakToFire=no`). Each boat gets an optional `dive` with
`down`, the first tick it is out of sight, and `up`, the first tick it is
fully up. A `sonic` table holds the `IsSonic=` weapons, the `TypeImmune=`
kinds and the `waves` in flight. All are left out when unused, so older saves
keep their bytes, state hash, setup key and behaviour. They are hashed under
the tags `DIVING01`, `DIVE0001` and `SONIC001` and cleared in
`setup_fingerprint_bytes`. Which sides have found which boat is not saved. It
follows from where everyone stands and is rebuilt after loading.

Loading rejects a `delay` above 2^20, a dive of no ticks or over 65025, a
`sights` radius of 0, a `dive` on a kind that cannot dive or with times no
match could reach, an `AmbientDamage=` or `Verses=` no rules could give, and a
wave with a weapon that is not in the table, an age of 20 or more, an id the
match has not given out, a damage above 2^24 or a position outside the range
that every saved point has.
Restart keeps whether the loaded save had boats that dive.

## Attack dogs and Terror Drones (#1852)

New matches store a `parasites` table after the setup fingerprint. It holds
`hunters`, keyed by kind, each with the scan distance in leptons, whether it
is `Natural` and its `SuppressionThreshold`, and the kinds that are infantry,
`Parasiteable=no`, `Unnatural` or repair depots. `leaping` holds the whole
unit of each dog or drone in the air, keyed by its id, and `riders` holds each
one inside a vehicle, keyed by the host's id, with the ticks to its next bite
and, after a heavy blow, the tick before which the host's death takes it too.

The table is omitted when no kind is a hunter, so older saves keep their
bytes, state hash and setup key, and their jumps stay ordinary shots. It is
hashed under tag `PARASIT1` and cleared in `setup_fingerprint_bytes`. Loading
rejects units in the table without hunters, a stored unit that is not a living
hunter with a weapon, a leap without its shot, a rider whose host is missing,
dead or infantry, and a bite clock outside 1 to the weapon's reload. Unit ids
stay unique across the map and the table. Restart keeps whether the loaded
save had the table.

## Walls (#1858)

New matches add buildable `Wall=yes` structures to the defence catalog and
intern their `ToOverlay=` targets plus any pre-placed map wall overlay kinds
before computing `setup_hash`. An optional `walls` table in `Sim` stores
configured `types` (`overlay`, `strength`, `armor`, `guard_range`,
`damage_levels`, `patch` for walls that can be built over and `crushable`
for fences and sandbags), the vehicles that drive through walls (`crushers`,
each with `Fences` or `Walls`), the
`WallHit` (`Wood`, `Wall` or `Absolute`) of each weapon that hurts walls,
the `WallHit` and damage of death weapons, of crashing planes (with an
optional `elite_crashes` for those with another elite gun, hashed under
`WALLELIT` when it is not empty) and of Crazy Ivan's bomb, and live
wall `cells` (`x`, `y`, `kind`, `hp`) in strict `(x, y)` order. Shells on
their way to a wall use the ground target of #1867.

When `walls` is empty it is omitted from JSON and from the state hash.
The loader looks for the table before it sets the match up
(`yr_sim::save::names_walls`), because walls change the list of kinds and
where the starting units stand. Older saves therefore keep their bytes,
hashes, building lists and restarts, and every other setup the loader tries
has the same walls. Such a match draws the walls of its map without the
simulation knowing them. When present,
`walls` is hashed under tag `WALLS001` and cleared in
`setup_fingerprint_bytes`. Loading rejects walls on legacy-kernel saves,
unsorted or duplicate cell entries, cells of a type that turns into another
overlay, out-of-range health, armor, guard range, damage levels or explosion
damage, missing terrain, wall cells whose terrain tile lacks the matching
`Overlay::Wall` or `Overlay::Fence` or carries a building, fence tiles
without their wall cell, crushers that flatten nothing, and wall kinds outside the session
roster.

## Airfields and aircraft (#1851)

`Role::Airfield` and `Factory::Aircraft` are appended after prior enum
variants so existing ordinals stay unchanged. `Factory::Aircraft` orders must
carry `Product::Unit`. `Support` adds an optional `aircraft_plants` map
omitted when empty (only populated when a `FactoryPlant` defines
`AircraftCostBonus` other than 1) and hashed under tag `SUPAIR01` only when
non-empty.

New matches store an optional `air` table (`Air`, holding `pads`, `flyers`,
`pad_aircraft`, and optional `repair_step` / `repair_ticks`) after the setup
fingerprint, and each aircraft unit carries an optional `flight` state
(`ammo`, `reload_left`, optional `repair_left`, `altitude`, `home`,
`pad_bound`, `phase`). `pad_bound` persists whether an aircraft is bound to an
airfield or was placed on the map with no free dock. Both tables are omitted
when unused, preserving bytes, state hash, setup key and flat movement on
older saves. When present, `air` is hashed under tag `AIRRUL01` (with optional
`AIRREP01` when dock repair is configured) and each `flight` under tag
`AIRFLT01` (with optional `AIRREP02` when `repair_left > 0`), and both are
cleared in `setup_fingerprint_bytes`. Queued demolition blasts and
`Event::BombExploded` carry an optional `altitude` field (`0..=10000`, omitted
when zero and hashed under tag `DEMALT01` only when non-zero, rejected when
air rules are absent) so ground bomb saves keep identical bytes and hashes.

In presentation histories, `TrailLaunch.height` stores terrain elevation plus
shooter flight altitude in leptons (`<= 65536`), `Source::Unit` and
`Source::Impact` carry an optional `altitude` field (`0..=10000`, omitted
when zero), `WithFlights` adds an optional `aim_altitudes` list sharing the
`MAX_AIMS` budget with `aims` (omitted when empty), and line trails ending at
an airborne target use `Emission::AirEnd(delta, shooter, altitude)` (omitted
for ground trails so existing save bytes are unchanged).

Loading accepts `hp == 0` on a unit only while its flight phase is `Falling`.
`validate_air` rejects `air` on legacy-kernel saves, `flight` without `air`
or on contained units, out-of-range dock counts or offsets, unknown flyer or
pad kinds, invalid ammo/reload/repair/altitude/ROT limits, `guard` on a
`PreventAttackMove` aircraft, duplicate or invalid `(pad, slot)`
reservations, and inconsistent phase invariants. `snapshot::restore` checks
`air_kinds_fit` against the session roster, `restore_engineers` accepts
`Role::Combat` for `Factory=AircraftType` sites in pre-airfield saves, and
`SetupMode.air` / `restart_mode().air` preserve whether the loaded save used
airfield rules.

### Walls stop shots (#1888)

New matches also store an optional `subject_to_walls` set of weapon source
identities inside `walls` (omitted when absent, hashed under tag `WALLSHOT`,
cleared in `setup_fingerprint_bytes`), an optional `ordered_hunters` set of
explicitly ordered leaping hunter unit ids inside `walls` (omitted when empty,
hashed under tag `WALLHUNT`, cleared in `setup_fingerprint_bytes`), and an
optional `stops_at_walls` flag on moving ground-to-ground projectiles whose
weapon carries `SubjectToWalls=yes` (omitted when false, hashed under tag
`WALLSTOP`, cleared in `setup_fingerprint_bytes`). Loading rejects
`subject_to_walls` on legacy kernels or without wall types, rejects
`ordered_hunters` without `subject_to_walls` or naming any id that is not a
live or leaping hunter with an active attack target, and rejects
`stops_at_walls` without `subject_to_walls`, with zero speed, on a weapon not
in `subject_to_walls`, or on a shot targeting a flying unit.
`SetupMode::wall_shots` and `restart_mode()` keep whether a loaded save had
wall-blocked shots enabled.

## Radiation and the Desolator (#1853, #1799)

New matches store an optional `radiation` table in `Sim` after the setup
fingerprint, holding `[Radiation]` parameters
(`RadDurationMultiple`, `RadApplicationDelay`, `RadLevelMax`,
`RadLevelDelay`, `RadLightDelay`, `RadLevelFactor`, `RadLightFactor`,
`RadTintFactor`, `RadColor`, `RadSiteWarhead` verses and synthetic source
id), `RadLevel` weapon and `DeathWeapon` source maps, `Radiation=yes` warhead
weapon sources, `ImmuneToRadiation=yes` kinds, `AreaFire` radiation
`deployers` with their stance and the `radius` and `edge` of their blast,
`SelfHealing=yes` unit and building kinds and `heal_ticks`, active `sites` in
sorted `(cell.0, cell.1, spread_leptons)` order (`cell`, `spread_leptons`,
`level`, `light_level`, `remaining`, `level_timer`, `light_timer`), and
`next_apply`. A deployed repeating `AreaFire` soldier (`FireOnce=no`) stores
`area_repeat: true` on its `FiringStance` (omitted when false and hashed
under `AREARAD1`).

When `radiation` is empty it is omitted from JSON and from the state hash, so
older saves keep identical bytes, state hashes, setup keys and events, and a
match restarted from an older save keeps `SetupMode::radiation = false`
(including keeping Demolition Trucks without radiation). When present,
`radiation` is hashed under tag `RADSITE1` and cleared in
`setup_fingerprint_bytes`.

`validate_radiation` rejects `radiation` on legacy-kernel saves, rejects
`area_repeat` stances without matching deployer rules, rejects invalid
`[Radiation]` parameters, out-of-range timers or `heal_ticks`, `next_apply`
above `application_delay` or non-zero with no active sites, more than 256
active sites, unsorted or duplicate `(cell, spread_leptons)` sites, sites
with zero or excessive `level`/`remaining` or placed outside the map, and
radiation weapon or deployer entries without `[Radiation]` parameters.

## Open-topped transports and Tank Bunkers (#1856, #1859)

Roster 11 (`ROSTER_FORTRESS = ["BFRT"]`) appends the Allied Battle Fortress
after roster 10 so every earlier slot keeps its number.

New matches store two optional simulation tables after the setup fingerprint,
both omitted from JSON and from the state hash when unused, cleared in
`setup_fingerprint_bytes`, and preserved on restart via
`SetupMode::open_topped` and `SetupMode::tank_bunkers` in `restart_mode()`:

- `open_topped` (`OpenTopped`, hashed under tag `OPENTOP1`): carries the
  carrier set, global `range_bonus` and `damage_multiplier`, and per-infantry
  open-topped weapon tables (`SlotChoice`, primary/secondary/elite weapon
  slots, without those that `FireInTransport=no` silences). A passenger
  between two rounds keeps `burst` like any other unit.
  `validate_open_topped` rejects the table on legacy kernels, out-of-range
  bonuses or missing transport rules.
- `bunkers` (`TankBunkers`, hashed under tag `TNKBNK01`): carries the host
  building set, eligible vehicle set, global `damage_multiplier`,
  `rof_multiplier` and `range_bonus`, penetrating weapon slots, pending entry
  orders (`orders: BTreeMap<u32, u32>`) and active occupants
  (`inside: BTreeMap<u32, u32>`). `validate_bunkers` rejects the table on
  legacy kernels, out-of-range bonuses, invalid penetrating slots, conflicting
  or stale entry orders, duplicate occupants, or occupants that are not
  stationary at their bunker centre.

Travelling projectiles add two optional fields, omitted when default:

- `boost` (`ShotBoost::OpenTopped` or `ShotBoost::Bunker`, hashed under tag
  `SHOTBST1` only when non-default) scales area blast damage on impact and is
  rejected when the corresponding table is absent.
- `penetrates_bunker` (`bool`, hashed under tag `PENBNK01` only when true)
  routes direct and splash impacts past an occupied Tank Bunker to the vehicle
  inside and is rejected when `bunkers` is empty.

`Event::OpenToppedFired` and `Event::BunkerWalls` are filtered in
`setup_fingerprint_bytes` and drive spatial audio, muzzle flashes, beams and
bunker wall animations in `yr-app`. Tank Bunker wall animation state is
presentation-only and is reconstructed on load (occupied bunkers start with
walls raised). Older saves without `open_topped` or `bunkers` keep identical
bytes, hashes and inert Tank Bunkers.

## Repair docks (#1885)

New matches store a `docks` table after the setup fingerprint. `bays` is
keyed by building kind and says whether the dock is naval, whether it is
`Powered=yes` and where it sits. `costs` holds the `Cost` of every vehicle
kind a dock takes, beside `step`, `interval` in ticks and `percent`.
`visits` is keyed by building id and holds the one unit on that dock and
its stage. The stage is entering, repairing with the tick the repair began
and the ticks to the next step, leaving, or waiting for a way out.

The table is omitted when the match has no `UnitRepair=yes` building type,
so older saves keep their bytes, state hash and setup key. It is hashed
under tag `DEPOTS01` and cleared in `setup_fingerprint_bytes`. Loading
rejects a table with visits or costs and no dock, numbers out of range, a
visit whose building is not a dock or whose unit is not on the map, moves
the wrong way for the dock or is of a kind it does not take, one unit on
two docks, a vehicle entering or being repaired for another owner or with
an entry order still waiting, and a stage that does not match where the
unit is. A leaving unit's cell must be beside the building, open to it and
held by no other vehicle. A waiting unit is on the dock or still driving
onto it. A unit driving on or off a dock keeps its `landing` cell, which
may be on the building.

A dock that changes sides can leave the player's passengers in a
computer's transport, which loads, as under mind control.

The table also lets its docks take a rally point, which is the building's
`rally` field. A save without the table that has one on a depot does not
load.

Restart keeps whether the loaded save had the table.

## Hover movement and powered units (#1857)

New matches add four tables. Older saves have none of them and keep their
bytes, hashes, setup key and behaviour. The setup fingerprint clears
them all.

- `terrain.hover` has the `Hover=` rate of the clear, rough, road, water,
  beach, ore and rock land types, hashed under `HOVRLAND`. Each rate is
  between 0 and 1.
- `hover` has `HoverBoost`, the ticks of `HoverAcceleration` and `HoverBrake`,
  and the vehicle kinds with `Accelerates=no`, hashed under `HOVER001`. A
  moving hovercraft also has `hover_motion` with its pace in 1/256 and its last
  heading, hashed under `HOVRMOVE`. A standing one has none.
- `docks.hovercraft` has the hovercraft that a shipyard takes, and whether a
  Service Depot takes them too, hashed under `DEPOTHOV`.
- `powered` has the vehicle kinds with `PoweredUnit=yes` (`units`), the
  buildings with `PowersUnit=` and whether low power stops them (`centres`),
  and the vehicles that stand still (`off`, left out when empty), hashed under
  `PWRUNT01`.

A save does not load when a rate, a boost or a tick count is out of range, a
unit other than a hovercraft has `hover_motion`, its pace is above the boost, a
centre powers a kind that needs none, or a stopped vehicle is missing, dead,
over water or still has an order.

Restart keeps whether the loaded save had these tables.

## Amphibious hover transports (#1850)

Roster 14 (`ROSTER_HOVER_TRANSPORTS = ["LCRF", "SAPC", "YHVR"]`) appends the
three amphibious transports after roster 13 so every earlier slot keeps its
number.

New matches store an optional `vehicle_transports` table (`VehicleTransports`)
on `Sim` after the setup fingerprint, omitted from JSON and from the state
hash when unused, cleared in `setup_fingerprint_bytes`, and preserved on
restart via `SetupMode::vehicle_transports` in `restart_mode()`. Keeping it
separate from `TransportRules` preserves exact bytes, setup keys and hashes
for every older save.

- `vehicle_transports` (hashed under tag `VEHTRN01`) carries `carriers`
  (`kind -> (capacity, size_limit)` for transports outside the legacy ground
  carrier list, such as amphibious hover transports) and `vehicle_sizes`
  (`kind -> size` for eligible tracked and hover vehicles).
- When `transports.rules` is absent while `vehicle_transports` is active and
  `transports` holds live orders or passengers, `Transports::hash` tags the
  runtime state under `VEHTRNST`.
- `transports.inside` may hold nested carriers (for example a Battle Fortress
  with infantry inside riding in an amphibious transport). Loading validates
  every nested passenger recursively, rejects cycles, forbids infested,
  deactivated, bunkered, docked, deployed or mind-linked vehicles inside a
  carrier, checks `Size` and `SizeLimit` totals, and checks that a carrier
  unloading or turning to exit is not on water.
- A tracked or hover vehicle disembarking from a transport keeps its
  `landing` cell during the exit step; `validate_units` permits `landing`
  for tracked and hover vehicles when `vehicle_transports` is active.

## Match score (#1923)

New matches store an optional `scores` table on `Sim`. It is absent from older
matches, and then it is omitted from JSON and from the state hash. It is
cleared in `setup_fingerprint_bytes` and kept on restart through
`SetupMode::scores` in `restart_mode()`.

- `worth` maps every kind that counts to its `Cost`, and `structures` lists
  the buildings among them.
- `sides` maps a side to its `built`, `lost` and `killed` counts, each split
  into `units` and `buildings`, and to `earned`, `spent` and `points`. A side
  without an event yet has no entry.
- `gone` maps the ID of a shooter that left the match to its side. It is
  present only while a projectile, sonic wave, charge, bomb, queued blast or
  falling plane still names that shooter.

The table is hashed under the tag `SCORES01`. Loading refuses a price outside
the range of a stat, a building kind without a price, an entry for the neutral
side, a negative or oversized total, and a `gone` shooter that still exists or
that nothing refers to. A match with the legacy kernels cannot have the table.

## Drop crates (#1860)

The match settings write `crates` only when it is on. A save without it is from
a match without crates, and its restart has none either.

Such a match adds these to the simulation. Everything is left out when
unused, and the setup fingerprint clears it.

- `crates.table` has the number of crates, `CrateRadius` in leptons, the
  fewest and most ticks that one stays, the share, value and water flag of
  each entry, the vehicles of `UnitCrateType`, `CrateGoodie`, `BaseUnit`
  and `HarvesterUnit`, the refineries, whether `Bases=` allows the
  construction-vehicle bailout, the home vehicles and yard of each owner,
  how to build each vehicle, and the part of the map in play.
- `crates.live` has the cell and the remaining ticks of every crate, oldest
  first. Zero ticks means that the crate stays until it is found. The table
  and the crates are hashed under `CRATES01`.
- A unit or a building has `boosts` when it holds a bonus. Bit 1 is armour,
  bit 2 firepower and bit 4 speed. It is hashed under `CRATEBST`.

The vehicles of crates and what they deploy into follow every other type in
the list of the match. They join it after the setup fingerprint.

A save does not load when it has crates or a bonus without the table, more
crates than the table allows, two on one cell, one outside the map, or a time
beyond the limits. Neither does one with a vehicle that cannot be built, a yard
that is not one, a factor out of range, entries out of order, a type past the
end of the list, or a table in a match whose settings have no crates.
