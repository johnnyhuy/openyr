---
name: gameplay-verification
description: Investigate OpenYR movement, combat, rendering, audio and replay discrepancies. Use for gameplay regressions, calibration and changes to docs/gameplay.toml.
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
   intermediate poses, including ticks either side of a reload. For combat,
   distinguish the firing pose, in-flight projectile, first visible contact,
   damage event and any target reaction. Check moving and stationary targets
   and record the first tick or display phase that diverges.
3. Compare equivalent simulation times under different redraw schedules.
   For rendering changes capture matched before and after views with the same
   camera, tick and phase. Include fractional pans, reversals and edge clamps
   when the camera matters. Check visible pixels against picking. Use isolated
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
   Run `mise run lint:gameplay` after editing the register. It validates
   references and Cargo targets. Run the affected group to confirm the test
   belongs to its target. The workspace run in `mise run check` requires one
   pass per registered name. On macOS `mise run ci` includes that check.
   Use `mise run performance` for a local timing sample only.
   The architecture check screens direct dependencies and explicit Rust
   spellings. Review indirect calls and iteration order manually.
   Review any native.rs digest change against docs/formats/native-kernels.md.
6. Update the register and PR with commands, counts, observations and gaps.
   Use implemented for internally tested behaviour, approximate for an
   uncalibrated model, missing for absent coverage and regressed for a known
   break. Give missing and regressed rows a positive issue number. Omit
   test and target for missing coverage. Reserve verified for measured inputs
   with independent evidence in a non-empty file under `docs/formats/`.
   Check the observation itself. Two matching runs establish repeatability.
   Publish the authored comparison and measurements in the commit-linked
   Markdown `verification-report` artifact with `gh pr-artifact publish --attach`
   so every image or video uses a GitHub user-attachment URL. Never use proof
   commits, `raw.githubusercontent.com` links or inline base64 HTML artifacts.
   Follow `docs/runtime-proof.md` for CLI commands, read-back checks,
   `mise run proof:audit` and privacy rules.
