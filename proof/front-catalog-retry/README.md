# Front save catalog retry

Before the fix, dismissing the catalog diagnostic sends the player to Main.
The baseline transcript stops at the corresponding failing assertion. The
fixed handler returns to Single Player, retries the recovered folder and
requires a fresh selection before confirming the exact path. The Pause
route stays available in the same test.

This run used the shared compositor with synthetic files. To reproduce its
output on the tested tree, run the following command.

```sh
OPENYR_SAVE_IDENTITY_PROOF=.tmp/fixed cargo test -p yr-app --bin openyr --locked failed_save_catalog_refresh_invalidates_old_load_rows_and_selection -- --nocapture
```

The recovered tree receipt checks that the patch on its original base
recreates the tree tested live with retail EB1 in the prior run. The new
executor lacks the retail data and prior local screenshots.
