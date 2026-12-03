# Retail window test directory checks

The Linux terminal recordings exercise both test entry points.

- `baseline.typescript` shows success against the missing explicit path on
  the parent source. Both retail fixtures had been skipped.
- `missing.typescript` shows both fixed tests rejecting the configured path
  with the directory diagnostic. Cargo exit 101 is expected.
- `empty.typescript` shows both fixed tests reaching fixture loading and
  rejecting missing EB1 data. Cargo exit 101 is expected.
- `home.typescript` shows both tests explicitly skipping with the override
  unset and the home install absent.

The proofs contain no game data. Retail fixture assertions, live window
input and physical macOS delivery were unavailable in this run.
