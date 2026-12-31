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
current-rules match the `SREF` members carry `Comet` through
`IsChargeTurret` and fire when the script attacks. Older saves without the
charge turret table keep them unarmed.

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
