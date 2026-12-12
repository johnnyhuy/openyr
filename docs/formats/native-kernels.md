# Retail numeric kernels

VERA20k reached a playable skirmish by checking shared numeric kernels against `gamemd.exe` and then writing the Rust to match those results. OpenYR had already copied the crate split and the fixed-point rule, and then filled the simulation with a SplitMix64 generator and a step that advanced a full speed on both axes. Diagonal movement and diagonal shots were about 41% fast, and no later system could share the retail random sequence.

The kernels below were read from the retail executable at `~/Games/RA2YR/prefix/drive_c/Westwood/RA2/gamemd.exe` (4,813,072 bytes, MD5 `fe2301a1f48841aa084aade100b25335`, image base `0x400000`). The Rust in `crates/yr-sim/src/native.rs` is a new expression of that behaviour. It does not include a disassembly listing.

## Random streams

Construction of a Random2 object is at `0x65c6d0`. A raw draw is `0x65c780` and a closed range is `0x65c7e0`. The object is 253 dwords: a flag byte, index 0, index 103, and 250 table words. The table is filled by the mixer at `0x65c8b0`. Its two 20-word tables are the data at `0x839644` and `0x839694`. Those words match the mixer constants in the GPL Generals `WWLib` sources.

`0x52fe17` builds two objects from the same 32-bit seed and copies one to the scenario at `+0x218` and the other to the global at `0x886b88`. Gameplay draws (scatter at `0x49f432`, and hundreds of other call sites) use one or the other. A draw on one does not advance the other. The older 15-bit generator at `0x65c640` has no direct calls in this build. A buffer filler calls the mixer for bytes and is not a third gameplay stream.

`Sim::new` takes the low 32 bits of its seed and builds both streams.
Both streams are in the state hash and in the snapshot. Pre-Random2
snapshots with `rng.state` keep their full SplitMix state, matching setup
and state hashes, and prior movement and projectile steps (#842).
See `docs/formats/save.md`.

Presentation pitch and sample choice still use the separate SplitMix generator. Retail voice selection can share a stream with the simulation. That split is not reproduced yet.

## Steps

A moving unit or projectile used to add `clamp(delta, -speed, speed)` on each axis. On a diagonal that travels `speed` on both axes in one tick. Retail scatter at `0x49f420` scales a heading with x87 sine and cosine instead. A new match moves at most `speed` leptons along the straight line, using the ceiling of the integer square root so the step does not run long, and snaps to the target once the remaining distance is inside that budget. Cardinal steps still land on exact leptons.

## Distance and scatter

Weapon range on a new match uses the lepton distance at `0x5f6440`. The sum of squares goes through the fast square root at `0x4cac40`, then the chop conversion at `0x7c5f00`. The building-footprint shrink later in that function is object data, not this kernel. The square root reads a generated 16384-entry adjustment. Each entry is the single-precision root, chopped toward zero, of the significand named by the index, stored with the exponent bias removed. The Rust builds an entry from the index when a distance is asked for. It does not keep a dumped table.

Scatter at `0x49f420` takes the low byte of one scenario Random2 draw. That byte is shifted into a signed 16-bit value, then `0x3fff` is subtracted, then the result is multiplied by the constant at `0x7e2810` (`0xbf19222d989f5e57`). Sine (`0x4cacb0`) and cosine (`0x4cad00`) share the scale `0x4522f983` and the table at `0x84f084`. The table is `sin(2 * pi * index / 8192)` chopped toward zero to single precision, except index 4096 (`0x250d3000`) and index 8192 (`0xa58d3000`). Those two are the residual of a full turn, and one ulp there changes the chopped coordinate. Cosine is the same table a quarter turn later. The final multiply and add run with the chop control word the first conversion leaves behind. A result whose cell, the coordinate divided by 256 toward zero, falls outside `0..512` restores both horizontal coordinates. A nonzero center flag then snaps both axes to the cell center at `+0x80`.

A new match treats a target as in range when this distance is within the weapon range. Matches saved before the Random2 change still compare squared distance, so their combat does not move. Movement steps stay on the integer square root above. The scatter result is pinned. Live shots do not call it yet.
