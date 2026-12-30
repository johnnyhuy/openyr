# Retail numeric kernels

VERA20k reached a playable skirmish by checking shared numeric kernels against `gamemd.exe` and then writing the Rust to match those results. OpenYR had already copied the crate split and the fixed-point rule, and then filled the simulation with a SplitMix64 generator and a step that advanced a full speed on both axes. Diagonal movement and diagonal shots were about 41% fast, and no later system could share the retail random sequence.

The kernels below were read from the retail executable at `~/Games/RA2YR/prefix/drive_c/Westwood/RA2/gamemd.exe` (4,813,072 bytes, MD5 `fe2301a1f48841aa084aade100b25335`, image base `0x400000`). The Rust in `crates/yr-sim/src/native.rs` is a new expression of that behaviour. It does not include a disassembly listing.

## Random streams

Construction of a Random2 object is at `0x65c6d0`. A raw draw is `0x65c780` and a closed range is `0x65c7e0`. The object is 253 dwords: a flag byte, index 0, index 103, and 250 table words. The table is filled by the mixer at `0x65c8b0`. Its two 20-word tables are the data at `0x839644` and `0x839694`. Those words match the mixer constants in the GPL Generals `WWLib` sources.

`0x52fe17` builds two objects from the same 32-bit seed and copies one to the scenario at `+0x218` and the other to the global at `0x886b88`. Gameplay draws (scatter at `0x49f432`, and hundreds of other call sites) use one or the other. A draw on one does not advance the other. The older 15-bit generator at `0x65c640` has no direct calls in this build. A buffer filler calls the mixer for bytes and is not a third gameplay stream.

`Sim::new` takes the low 32 bits of its seed and builds both streams. `next_random` draws the scenario stream. Both streams are in the state hash and in the snapshot. An old snapshot whose `rng` value is only `{ "state": N }` still loads, using the low 32 bits of `N` as that seed. See `docs/formats/save.md`.

Presentation pitch and sample choice still use the separate SplitMix generator. Retail voice selection can share a stream with the simulation. That split is not reproduced yet.

## Steps

A moving unit or projectile used to add `clamp(delta, -speed, speed)` on each axis. On a diagonal that travels `speed` on both axes in one tick. Retail scatter at `0x49f420` scales a heading with x87 sine and cosine instead. The simulation now moves at most `speed` leptons along the straight line, using the ceiling of the integer square root so the step does not run long, and snaps to the target once the remaining distance is inside that budget. Cardinal steps still land on exact leptons.

The retail lepton-distance routine, the one weapons use for range, is not the function pinned here. Range checks still use squared Euclidean distance. The x87 scatter heading is not emulated. Those two are the next kernels to pin the same way, by executing the retail body and checking the Rust against its results, before any wider combat or movement port treats them as settled (#834).
