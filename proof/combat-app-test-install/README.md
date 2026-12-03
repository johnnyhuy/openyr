# Configured retail combat compositor tests

`baseline.typescript` records the parent reporting eight passes with a missing
explicit install and no default home install. `missing.typescript` shows the
same eight cases stopping at the configured-path check on the fixed source.
`empty.typescript` shows those cases entering their fixture loaders and failing
on missing assets. Both fixed probes intentionally return Cargo exit 101.

Create an empty temporary directory and use its nonexistent child for the
missing-path case. Set `OPENYR_GAMEDIR` to either path and run
`bash combat-configured-cases.sh` from the source tree. The script contains the
eight full Rust test names. The optional fallback is exercised by normal CI
when the variable is unset.

These probes exercise test selection and rejection of invalid environments.
A real installation is required to run the test rendering assertions.
