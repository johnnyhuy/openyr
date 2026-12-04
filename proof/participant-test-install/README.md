# Participant integration test install checks

The five Linux terminal recordings use the three app participant tests.

- Baseline reports three passes after silently skipping a missing configured directory.
- Missing and regular paths fail directory validation in each test with expected Cargo exit 101.
- An empty directory fails at the required EB1 map or rules fixture with expected exit 101.
- The unset override produces three explicit optional skips when the home install is absent.

The fixtures contain no game data. The recordings cover fixture selection
and failure behavior. Retail setup, AI, and save assertions require an install.
