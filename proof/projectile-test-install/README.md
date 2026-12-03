# Configured projectile renderer tests

The `baseline` recordings show four body tests and two trail tests reporting
success on the parent with a missing override and no home install. The two
fixed recordings show all six failing with the expected Cargo exit 101 for
a missing path or for an empty directory.

To reproduce, create an empty directory inside the checkout's `.tmp` folder
and set `OPENYR_GAMEDIR` first to a missing path and then to that directory.
Run the following command on the fixed source for both paths.

```sh
cargo test -p yr-render --lib --locked -- projectiles::tests::retail_ projectiles::trail_tests::retail_ projectiles::trailer_tests::retail_ --nocapture
```

The first probe checks the path diagnostic. The second reaches the art
fixture and fails on missing data. The existing source comparisons require
a complete retail install.
