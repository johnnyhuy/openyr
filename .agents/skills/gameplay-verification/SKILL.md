---
name: gameplay-verification
description: Investigate OpenYR gameplay discrepancies and collect reproducible, bounded evidence.
---

1. Find the issue and corresponding row in `docs/gameplay.toml`. Record the
   build, input source, seed, command ticks, speed, camera, display times and
   first symptom. Separate an independently measured value from a design
   assumption or a value printed by this engine.
2. Reduce to an authored fixture. Run the narrowest `mise run test:<group>`
   (movement, animation, rendering, combat, audio, replay, save-load or
   determinism). Prove a regression goes red at the expected tick and field on
   the old code. Restore any deliberate perturbation before checking green.
   For new coverage, show a negative control. Keep ordered events and
   intermediate poses, including ticks either side of a reload.
3. Compare equivalent simulation times under different redraw schedules.
   For rendering changes capture matched before and after views with the same
   camera, tick and phase. Check visible pixels against picking. Use isolated
   receipts per docs/runtime-proof.md for runtime captures. Keep installed
   files and frames private. Run `mise run test:installed` with an explicit
   OPENYR_GAMEDIR for required audio decoding. Optional skips prove nothing.
4. Compare in memory or use `mise run proof:compare before after` for exact
   files. It streams 64 KiB blocks and reports the first differing byte.
   Never rewrite expectations from a run. Check counts against the full plan.
   A budget exhausted before completion is a failure. Keep at most one
   mismatch pair by default. Estimate frame count and bytes and get explicit
   opt-in before a large capture. Use a new temporary directory with cleanup
   on success and failure. Move selected evidence and required receipts with
   their verified builds outside scratch before cleanup. Leave shared targets,
   existing evidence and other worktrees alone.
5. Reuse the Cargo target. The test runner defaults to two build jobs and two
   test threads. Lower CARGO_BUILD_JOBS and RUST_TEST_THREADS on busy hosts.
   Run `mise run check` once for the full gate. It checks registered test
   names in the same workspace run. Use `mise run performance` for a local
   timing sample only. The architecture check screens direct dependencies and
   explicit Rust spellings. Review indirect calls and iteration order manually.
   Review any native.rs digest change against docs/formats/native-kernels.md.
6. Update the register and PR with commands, counts, observations and gaps.
   Use implemented for internally tested behaviour, approximate for an
   uncalibrated model, missing for absent coverage and regressed for a known
   break. Link an issue for either gap. Reserve verified for the recorded
   inputs backed by independent evidence. Passing two runs proves consistency
   only. Attach shareable authored evidence and verify the upload.
