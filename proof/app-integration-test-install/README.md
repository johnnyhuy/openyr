# Configured terrain and structure-service tests

The parent treats a missing override as an optional home install and reports
three passes in this executor. The fixed recordings show all three tests
failing at lookup for a missing path, then failing on missing EB1 data for an
empty directory. Both fixed probes intentionally return Cargo exit 101.

Set `OPENYR_GAMEDIR` first to a nonexistent path and then to an empty
fixture directory. Run this command from the repository for both paths.

```sh
cargo test -p yr-app --locked --no-fail-fast --test terrain --test services -- --nocapture
```

With a valid retail install, these tests exercise EB1 terrain, the repair and
sell controls, the repair simulation and save round-trip behavior.
