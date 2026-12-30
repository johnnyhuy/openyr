---
name: openyr-ci
description: Reproduce OpenYR lint, proof-helper, packaging or CI failures and update the shared mise checks. Use gameplay-verification for behaviour and visual comparisons.
---

Start at the first failing task in the required `test` job. Compare its commit,
runner, `mise --version`, `mise exec -- rustc -Vv` and relevant tool version
with the local checkout. A failure acquiring a runner or installing a tool
happens before the checks. Keep signature verification enabled. The CI mise
version is in `.github/workflows/ci.yml`.

From the repository root, use `mise run --dry-run ci` to see the task order.
Run the failed task by name before changing code.

- For a lint failure, run the corresponding `lint:*`, `fmt` or `clippy`
  task. Keep the locked workspace, all targets and warnings denied. Check
  an intentional nonzero subprocess status explicitly in the caller.
- For `test:proof`, reproduce the fault in a disposable fixture. Cover
  the failure and a working control. Verify rejected builds leave no usable
  receipt. See `docs/runtime-proof.md` for source and executable checks.
- For export accounting, run `test:observation`. For compiler or linker
  errors, `test:helpers` builds into a temporary prefix without running Wine.
  The macOS `test:package` task checks the extracted ZIP with ad hoc signing.
- For a register failure, run `lint:gameplay`, then the affected
  `test:<group>` to check the named test on the declared Cargo target.

Put common checks in `mise.toml`. Demonstrate a new check rejects a bad
input and succeeds after correction. Run the widest applicable task once.
On macOS, `mise run ci` includes `mise run check`. Elsewhere use `check`
and report what still needs macOS. Distinguish optional skips from exercised
fixtures. Record the first failure, fix and final counts. Follow `AGENTS.md`
for redacted terminal evidence. Publish it as a Markdown `verification-report`
with `gh pr-artifact publish --attach` using `docs/runtime-proof.md`, then
verify with `mise run proof:audit`. Never use proof commits or inline base64
HTML workarounds. Check the required job on the exact head before merging.
The separate `ci-verification` artifact summarises that run.

For report failures, inspect the PR artifacts workflow and the triggering CI
attempt. Run `mise run test:proof` for matching, stale-run and read-back
fixtures. Keep the publisher on trusted default-branch code. Never pass
PR scripts, logs or downloaded build outputs to this write-enabled job.
