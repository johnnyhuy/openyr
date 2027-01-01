# AI teams (`AIMD.INI`)

`RA2MD.MIX/LOCALMD.MIX/AIMD.INI` holds the skirmish computer's task forces,
scripts, teams and triggers. `yr_rules::AiData::load` types that file.
It does not issue orders. Attack behaviour stays on #688.

The four list sections name records in file order:

- `[TaskForces]` has 132 IDs. Each section has `Name`, `Group` and numbered
  `count,Type` lines. Retail counts stay at or below 20, and the highest
  numbered slot is 4. The count is one integer on that slot.
- `[ScriptTypes]` has 88 IDs. Each section has `Name` and numbered
  `action,argument` lines. Both numbers are kept as written. A retail
  argument reaches 196965. The file does not say what an action number
  does.
- `[TeamTypes]` has 163 IDs. Each section names `Script` and `TaskForce`
  and copies the boolean and integer keys in that section. A listed ID
  with no section is kept empty.
- `[AITriggerTypes]` has 165 rows. The key is the trigger ID. The value
  is 18 comma columns. Column 1 is the name and column 2 is the team ID.
  The other 16 columns are stored in order and not named. Every retail
  team, script and task force reference resolves.

A slot index that does not fit in `u32`, or a member count that does not
fit in `i64` or is negative, is a warning. The neighbouring valid slots
stay. Reused indexes and list IDs keep the last value and the first
position. `mix-dump rules <gamedir> <team id>` prints the team, its
members, its raw script steps and the trigger names that point at it.

Allied Bombard - E1 (`0A6E452C-G`) is the checked attack team. It is not a
base defense, it autocreates, its max is 1 and its priority is 5. Its
task force `0A6E441C-G` is two `SREF`. Its script `0607B8FC-G` is
`54,0` then `53,0`, `0,7`, `49,0`, `0,2` and `0,1`. Trigger `0C0C7AEC-G`
names that team. The fourth stored column is `GATECH`. In a new
match the `SREF` members fire `Comet` through `IsChargeTurret` when the
script attacks. They stay unarmed in older saves.

`yr_sim::ai::AttackTeam` can run that script when a controller is armed
with it. `SkirmishAi::new` leaves the team unset. A skirmish session arms
this team after the setup fingerprint when the file, member kinds, script
and gather distance all resolve. Earlier saves keep that fingerprint, so
an unarmed payload still loads. A new match stores the armed team.
Member counts above 20, more than five slots, or a script longer than 32
lines are rejected rather than allocated. The session also rejects those
shapes and leaves the opponent unarmed. Kinds used only by the team are
appended after the fingerprint, same as deployment vehicles.

ModEnc's script-action list names the four actions this team uses:

- 54 regroups the members on neighbouring passable cells beside the
  owner's construction yard, or the lowest id owned building if it has
  no yard.
- 53 gathers them on a ring `AISafeDistance` cells out from the lowest
  id enemy building, then up to four cells further if that ring cannot
  seat everyone. Retail `[General]` sets the distance to 20. A map
  `[General]` override replaces it. The integer is kept when it parses.
  Only values from 1 to 64 are seated. A missing key, a non-integer, or
  any other integer is not used as a search size. The line completes
  when every member is within the seated distance.
- 0 attacks one quarry. Argument 7 is limited to the building kinds the
  caller marked as base defenses, 2 is any enemy building, 1 is any
  enemy unit or building, and 0 cancels the attack. The live session
  marks buildings with `BaseNormal=no` that are not walls, in rules
  order, and keeps the first 32. Walls stay out of that list. Other
  arguments hold the team on that line. The nearest quarry wins, and
  the lowest id breaks a tie. The line completes when none remain.
- 49 with argument 0 records success and continues. Any other argument
  holds the team on that line. The mark is scored when that life
  dissolves, which is when the script finishes or every member is gone.
  The weight then moves and stays inside the trigger minimum and maximum.

  Retail Allied Bombard starts at 50, with minimum 10 and maximum 50.
  Those three columns follow the comparator. `[General]` sets
  `AITriggerSuccessWeightDelta=20`, `AITriggerFailureWeightDelta=-50`
  and `AITriggerTrackRecordCoefficient=1`. A missing key or a value that
  does not parse is not used. A map `[General]` override replaces the
  rules value. An integer delta is kept even at the `i64` limits. A
  coefficient that does not fit in a six-place decimal is dropped.

  The count includes the dissolution being scored. `successes /
  dissolutions` is truncated to six decimal places. On success the
  historical term is `max(0, successes * (ratio - 0.5))`. On failure it
  is `min(0, successes * ((ratio - 0.5) * coefficient))`. That term is
  added to the current weight with the matching delta. The live session
  arms this weight with the script. Inverted bounds leave the script
  armed and the weight unset. A missing delta or coefficient does the
  same. Team members stay out of the generic scout and attack wave.
  While the team still needs members, the factory that builds them
  queues that kind and does not spend the queue on the first generic
  vehicle. The session offers those members, and the catalog buildings
  that unlock them, after the setup fingerprint. For Allied Bombard
  that is the country's radar, the battle lab, and `SREF`. A missing
  prerequisite holds the war factory. Once two prism tanks are in the
  field the generic vehicle is queued again. A team that has already
  formed its maximum does not ask for replacements.

Any other action number holds the team on that line. A destroyed team
does not reform once `max` teams have been formed. Team members stay out
of the generic scout and attack wave. Posts, membership and the script
index round-trip through the simulation save.

```sh
cargo test -p yr-sim allied_bombard_regroups_then_attacks_the_defense_before_the_base -- --nocapture
cargo test -p yr-sim gather_ring_uses_retail_ai_safe_distance -- --nocapture
cargo test -p yr-sim action_49_adjusts_the_weight_when_the_script_finishes -- --nocapture
cargo test -p yr-sim a_destroyed_team_that_missed_action_49_loses_weight -- --nocapture
cargo test -p yr-sim war_factory_queues_the_attack_team_before_the_generic_vehicle -- --nocapture
cargo test -p yr-app --lib allied_bombard_session -- --nocapture
cargo test -p yr-app --test retail eb1_arms_allied_bombard_and_regroups_prism_tanks -- --nocapture
cargo test -p yr-app --test retail eb1_builds_allied_bombard_prism_tanks -- --nocapture
```

```sh
mix-dump rules <gamedir> 0A6E452C-G
cargo test -p yr-rules --test retail --locked allied_bombard_team_matches_retail_aimd -- --nocapture
```

## Base defences

In a new match a computer builds defences round its base (#1813). Older
saves have no plan and build none. A plan belongs to its controller, so two
computers each plan their own base.

### What the rules give

| Key | Allied | Soviet | Third side |
| --- | --- | --- | --- |
| `[AI]` list | `GAPILL`, `ATESLA`, `NASAM` | `NALASR`, `NABNKR`, `TESLA`, `NAFLAK` | `YAGGUN`, `YAPSYT`, `NATBNK` |
| `[General]` counts | 25, 20, 6 | 25, 22, 6 | 25, 22, 6 |

The keys are `AlliedBaseDefenses`, `SovietBaseDefenses` and
`ThirdBaseDefenses`, then the same names ending in `DefenseCounts`.
`AIForcePredictionFudge=5,25,80` is a percentage and `PowerSurplus=50` is an
amount of power. Each type carries `AntiArmorValue`, `AntiInfantryValue` and
`AntiAirValue`, which are 0 when missing.

ModEnc's pages for the
[Allied](https://modenc.renegadeprojects.com/AlliedBaseDefenseCounts),
[Soviet](https://modenc.renegadeprojects.com/SovietBaseDefenseCounts) and
[third](https://modenc.renegadeprojects.com/ThirdBaseDefenseCounts) counts
order the three numbers from the hardest difficulty to the easiest. The
Soviet page calls them the most a computer builds. Its page for
[AIForcePredictionFudge](https://modenc.renegadeprojects.com/AIForcePredictionFudge)
and the comment beside that key in `rulesmd.ini` describe the choice.

- The computer adds up the money its enemy has in armour, infantry and
  aircraft. Each sum is off by a random amount, up to the fudge either way.
- It answers the largest. Each defence it can build is as likely as its value
  against that force.
- Rocketeers, airships and V3s count as aircraft.
  `ConsideredAircraft=yes` marks all of them except the V3, so OpenYR counts
  any unit that launches a missile as well.

These pages do not say when a computer builds the first one, where it goes,
how far apart they stand or how it pays for them.

### What OpenYR chose

A match has no difficulty setting, so every computer uses the middle number.
A defence is planned only if it can fire in OpenYR and has a value against
something. On the third list only the Gattling Cannon can fire yet (#1808), so
a Yuri computer plans up to 22 of those and nothing else. A computer without a
plan is offered nothing it did not build before.

The other choices are constants in `ai/defences.rs` and `ai/defences/sites.rs`.

| Choice | Value |
| --- | --- |
| Before the first | A refinery, a barracks and a war factory stand, and the army has 12 units or orders |
| Most at once | 3 for each other building in the base, up to the count |
| Money kept back | 2,000 credits after every order is paid for |
| Between two | 300 ticks, or 300 after a search that finds nothing. An extra plant or a radar without room has its own wait of 300 and does not hold a gun back |
| Saving for one choice | 2,700 ticks, then the enemy is weighed again |
| Radar or battle lab | Bought only for a defence that needs it, and saved for in the same way once 3 defences stand |
| Bunkers | One at a time until soldiers fill it or 2,700 ticks pass without another coming |
| No room once built | Kept for 1,800 ticks, then cancelled and paid back. Nothing more is ordered for 2,700 ticks, and up to four times that when it keeps happening |
| Spread | At least 6 cells apart while there is room, nearest the enemy first |
| Kept clear | 3 cells before a factory door, 2 round a refinery, and lines from it to the nearest ore and to the ore that miners are working |
| Round each one | A ring of cells that a tank could drive, with no ore in it |
| After a loss | Nothing within 4 cells of that spot for 2,700 ticks. The last 16 losses count |

The ring is checked when the defence is placed. A building, a wall, water or
a cliff breaks it, so a defence never closes a gap between two buildings.
Units are not counted. The base can still build something else beside the
defence later.

A shortage of power is answered with a power plant before anything else, once
it can be paid for outright. While the army is short of units they take the
income first. After 7,200 ticks without enough power the computer orders no
new unit for up to 2,700 ticks, until the plant is paid for. A computer with
no income then trains units again and saves once more 7,200 ticks later.

The units come first because a poor computer runs out of credits before it
runs out of build speed. Under attack, buying the plant sooner lost more
bases. The table compares other rules with never holding a unit back, over
Allied computers in the harder set below.

| When the plant comes before new units | Matches | Yards gained | Yards lost | Ticks short of power |
| --- | --- | --- | --- | --- |
| After 9,000 ticks | 1,260 | 0 | 1 | 4 fewer |
| After 7,200 ticks, as now | 1,260 | 2 | 5 | 35 fewer |
| After 5,400 ticks | 1,260 | 1 | 13 | 129 fewer |
| When the credits in hand cover it, whatever units still owe | 720 | 0 | 5 | 970 fewer |
| At once | 150 | 2 | 8 | 1,341 fewer |
| Before the battle lab that causes the shortage | 240 | 1 | 8 | 7,860 fewer |

An extra plant also comes before a defence that would leave less than
`PowerSurplus` spare. The first plant goes where it always did. Extra ones,
and a radar or battle lab bought for a defence, go to the side away from the
enemy if there is room with the same clearances. If not, the search the
computer uses for its other buildings may put them anywhere. A finished one
that fits nowhere is given up in the same way as a defence.

Soldiers may never reach a bunker. One more is then tried somewhere else, in
case the place was the trouble. If that stays empty as well, no third is
built, because it would do nothing either. Empty bunkers do not use up the
count, so other defences take their place, and bunkers start again once
soldiers go in.

Only weighing the enemy for a new choice draws from the match's random
numbers. The three estimates take one each, or none when the fudge is 0. The
choice takes one more if a defence that can be built now answers that force.
If none does, nothing is chosen and the enemy is weighed again after 300
ticks. One decision looks for one place at most, among no more than 4,096
cells. Rules that ask for hundreds of defences, or for negative or huge
values, are cut to what a plan can hold. A type's own build limit is not
looked at here, and no installed defence on these lists has one.

### What was measured

None of this has been compared with the original game. These runs compare
OpenYR with itself, before and after the change. Each side played ten seeds on
six installed maps from a mobile start. The human's side sat still behind one
guard post.

| After 20 minutes | Allied before | Allied after | Soviet before | Soviet after |
| --- | --- | --- | --- | --- |
| Defences | 0 | 1.8 | 0 | 6.9 |
| Credits | 4,682 | 2,593 | 11,228 | 2,581 |
| Credits mined | 6,558 | 6,558 | 6,680 | 6,550 |
| Ticks short of power | 12,716 | 3,977 | 0 | 0 |
| Units | 13.7 | 13.7 | 12.9 | 12.7 |
| Attack waves | 3.0 | 3.0 | 2.1 | 2.1 |

No miner stopped for good.
A Soviet miner took 1,292 ticks a trip against 1,285, so in some matches its
last load came in just after the 20 minutes.

In a harder set the human's side also sent four tanks every two minutes. The
same map and seed were played before and after. The Allied computer still had
its yard after 20 minutes in 534 matches of 1,260, against 538. It gained 20
and lost 24, which is no more than chance.

In another set 12 tanks attacked together at ten minutes. The Soviet computer
destroyed all 12 in 116 matches of 120, against 103. The Allied computer did
so in 44 of 220, against 45.

A Yuri computer was measured later, when the Gattling Cannon could fire. It
built no defence before. On the same six maps with ten seeds it had 1.1
cannons after 20 minutes from a mobile start and 4.1 from a built one. It was
never short of power, and from the built start its army was a little smaller,
at 10.3 units against 11.0. The cannons made no difference to what it kept.
With four tanks every two minutes it still had its yard in all 120 matches,
before and after. With 12 tanks at ten minutes it destroyed them all in 99 of
120, before and after.

A computer that starts with a built base gives almost the same match for every
seed, so that start was measured on 30 installed maps instead, one match each.
It has a miner that nobody sends to work, which was so before #1813, so an
Allied or Soviet computer has only the credits it starts with. #1826 sends
that miner out. The table has neither change, each alone, and both. Ten more
maps were left out because they took too long to run (#1828).

| Of 30 matches | Neither | Defences | Miners | Both |
| --- | ---: | ---: | ---: | ---: |
| Allied, four tanks every two minutes, yard kept | 7 | 4 | 19 | 13 |
| Allied, 12 tanks at ten minutes, yard kept | 2 | 3 | 7 | 4 |
| Allied, 12 tanks at ten minutes, all destroyed | 0 | 1 | 6 | 1 |
| Soviet, four tanks every two minutes, yard kept | 30 | 29 | 30 | 30 |
| Soviet, 12 tanks at ten minutes, yard kept | 29 | 23 | 29 | 29 |
| Soviet, 12 tanks at ten minutes, all destroyed | 28 | 25 | 28 | 28 |

So this start needs its miner. With no income, defences use up the credits that
would have replaced lost tanks. With both changes neither of these two does worse
than with none. An Allied computer would still do better with the miner alone. In
its first three minutes it can spend about 2,800 credits on four Pillboxes and a
power plant, and then has nothing left for tanks. Keeping back 4,000 or 6,000
credits instead of 2,000 did not cure that. It only left almost no defences.
Against one weaker attack the defences helped even without the miner. With a
single tank every four minutes, on six maps with three speeds of tank, the
Allied computer kept its yard in 25 of 36 matches against 13.

The miner makes no difference to a Yuri computer. Against four tanks every two
minutes it kept all 30 yards with and without the changes. It destroyed all 12
tanks in 25 matches against 24, and kept its yard in 25 against 27.

From a mobile start on the same 30 maps, every count with both changes was
within one of the count with neither, for all three sides and both attacks.

In an optimised build a search takes up to about 0.2 ms, on maps of 200x200
and 277x277 cells. That holds for a full base among 620 units and for four
refineries with four miners at the far side of the map.

### Left for later

- Walls in place of a gun (`AIPickWallDefensePercent`).
- Sending units home to answer an attack.
- The Psychic Tower and the Tank Bunker on the third list, once they work.
- A difficulty setting, which would choose the other two counts.

```sh
cargo test -p yr-rules base_defence
cargo test -p yr-rules --test retail base_defences_and_their_values
cargo test -p yr-sim ai::defences
cargo test -p yr-app --lib session::base_defences
```

## Idle miners

In a new match a computer sends each idle miner of its own to harvest
(#1826). Older saves carry no flag for this and never send one. The miner
goes through the same order a player gives with a click, so it chooses
its ore and its dock the way it already does. No second gathering loop
was written, and the look draws no random numbers.

A miner counts as idle when it is alive, has no harvest state, no move
target, no attack or guard order and no building to walk into, is not
leaving a factory or a transport, is not being repaired, is not deployed
or deploying, and is not a slave working for a structure. Taking fire
alone does not keep it at home, because a miner has no fleeing order in
this engine for the look to protect. The player's own miner is never
sent. It waits for a click, as before.

The look runs every 150 ticks on the controller's own decision step.
One look scans the map once for all of that owner's idle miners and
finds the nearest ore for each. A miner is sent only when its owner has
a live refinery. When the nearest ore can be reached it gets the plain
order, exactly as before. When it cannot, one search outwards from the
miner over ground it can enter finds the nearest ore that can be, and
the miner is ordered to that cell. It keeps working that patch after
each delivery instead of choosing again by nearest ore. A miner that
already carries a full load goes home whatever the ore looks like, and
one with part of a load and no ore it can reach goes home with it. A
miner with no refinery stays where it is even when a replacement is on
offer, and goes out after the replacement stands.

In an older match the ordinary loop then chooses the nearest ore when that
patch runs out, which can be ore that cannot be reached, and the miner waits
there for good. In a new match the loop itself only picks ore that can be
reached (#1830, `docs/formats/rules.md`). This look then gives each idle miner
the plain harvest order and searches for nothing.

The reach check goes through `Routes::can_harvest_at`. A full path search
for every miner was too slow. On a 200x200 map with eight miners and ore
walled into a corner, one look took 262 ms in an optimised build. Sharing
one flood search between them brought the whole tick that carries the look
to 4.2 ms at worst, and twenty such looks to 60 ms together. Since #1828
the check is a lookup and needs no search. A failed outward search is
shared by every miner in the same enclosed area, so four miners behind
one wall cost one search a look between them. The times come from the
ignored `measure_the_miner_look_on_a_large_map` test in `yr-app`, before
#1828, and the count from a test in `yr-sim`.

A live miner still holds back the stand-in income a refinery without a
miner would get, even while it stands idle with nothing to gather.
Letting that income return while a miner waits is a separate choice,
and this change does not make it.

Yuri's miner vehicle cannot gather as a vehicle in OpenYR. It carries
no harvester role in a match, and a player's harvest click on it does
nothing today, which a session probe on EB1 confirmed. The look leaves
it standing, and a Yuri computer earns through the slaves of its
deployed refinery as before. Mind control is not in the engine yet, so
nothing here handles it. A miner that changes owner by the owner
commands the engine does have follows its new owner at the next look.

None of this has been compared with the original game. The original
sends its miners out by itself, and the 150 tick interval is an OpenYR
choice. The runs below compare OpenYR with itself, before and after,
over 18,000 ticks on three installed maps with both starts and seed 7.
Four player tanks attacked the computer's yard every 3,600 ticks.

| Built start | Earned before | Earned after | Buildings after | Yard kept |
| --- | ---: | ---: | ---: | --- |
| INVASION, Allied | 0 | 6,500 | 21 | yes, both |
| INVASION, Soviet | 0 | 6,500 | 17 | yes, both |
| INVASION, Yuri | 5,500 | 5,500 | 14 | yes, both |
| EB2, Allied | 0 | 6,000 | 16 | yes, both |
| EB2, Soviet | 0 | 6,000 | 15 | yes, both |
| EB2, Yuri | 5,600 | 5,600 | 16 | yes, both |
| EB5, Allied | 0 | 7,925 | 21 | yes, both |
| EB5, Soviet | 0 | 8,850 | 18 | yes, both |
| EB5, Yuri | 5,800 | 5,800 | 18 | yes, both |

The Allied and Soviet computers spent the new income as it went,
ending with 15 to 21 buildings against 10 to 12 before, and the same
number of units. These raids were too weak to tell the two apart. The
30 maps under "Base defences" above are the better test, and there an
Allied computer kept its yard in 13 matches against 4. Mobile starts were unchanged in every row,
because a mobile miner already harvests. Yuri rows were unchanged in
every row. The slowest single tick in a run sat between 0.2 ms and
33 ms on both sides on this shared machine, with spikes on both sides,
and the look itself is measured above.

```sh
cargo test -p yr-sim ai::miner_tests
cargo test -p yr-app --lib session::idle_miners
cargo test --release -p yr-app --lib session::idle_miners::tests::measure_the_miner_look_on_a_large_map -- --ignored
cargo test --release -p yr-app --lib session::idle_miners::tests::measure_idle_miners_matrix -- --ignored
```

## Stuck structures

In a new match a computer that finishes an ordinary structure and finds no
room takes the money back after a while, orders the next structure that fits
and tries the blocked one again later (#1821). Older saves leave the rule off
and behave as before. Nothing here has been compared with the original game.

The timings reuse the constants in `ai/defences.rs`. While a finished order
cannot be placed, the computer looks again every 300 ticks so it does not
scan every 30-tick decision. After 1,800 ticks without room it cancels the
order and refunds what was paid, clamped to the save credit limit. That two
minute wait gives moving units time to clear a tight spot without stalling
the yard for the match.

The given up kind then rests for 2,700 ticks, or three minutes at Normal
speed. That window lets smaller structures finish and expand the base before
the blocked one is checked again. Each consecutive failure adds another 2,700
ticks up to four times that, or 10,800 ticks, so essential structures such as
a refinery, war factory or radar are still retried while an impossible spot
costs little.

Resting is tracked per building kind. While one kind rests, the computer
walks the same build list in the same order and skips only what is resting.
When a rest expires, the computer checks whether a legal site exists before
paying again. If none exists, the kind rests longer with no order and no
cancel loop. Placing the structure clears its rest record.

A computer that always finds room places on the same tick and cell as before
and draws no random numbers. Base defences and any extra plant or unlocking
structure bought by `BasePlan` keep their own lines and are not handled
twice. A lost or packing construction yard pauses placement instead of
cancelling a waiting order.

These runs compare OpenYR with itself in an optimised build, before and after
the change, across six installed maps (`EB1.MMX`, `EB2.MMX`, `EB3.MMX`,
`EB4.MMX`, `EB5.MMX` and `XMP29U2.MAP`) for 18,000 ticks with both starts and
all three sides. The human side kept a high-health building so the computer
did not stop early. Across all 36 matches every structure found room, with 0
give-ups and 0 differences in buildings, defences, units, credits, power or
yard survival.

On `EB1.MMX` from a mobile start with walls leaving two open rows between
bands, the old code left Allied stuck on `GAREFN`, Soviet on `NAREFN` and
Yuri on `YABRCK` for all 18,000 ticks. With recovery enabled each computer
gave up the blocked structure once, refunded its cost and built what fit
(`GAPILE` for Allied and `NAHAND` for Soviet), with nothing left stuck.

On a crowded 200x200 base with 20 `base_normal` buildings, 620 units, 6
offered structures and every open cell walled off over 18,000 ticks in an
optimised build, the average decision tick dropped from 1.20 ms before to
0.045 ms after, with a worst decision tick of 5.69 ms against 57.78 ms.

```sh
cargo test -p yr-sim --lib ai::stuck
cargo test -p yr-app --lib stuck_structures_leave_the_setup_key_alone_and_restart_keeps_them
```
