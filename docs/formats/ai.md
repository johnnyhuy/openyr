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
names that team. The fourth stored column is `GATECH`.

```sh
mix-dump rules <gamedir> 0A6E452C-G
cargo test -p yr-rules --test retail --locked allied_bombard_team_matches_retail_aimd -- --nocapture
```
