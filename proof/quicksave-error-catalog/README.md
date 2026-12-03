# Save catalog recovery after F5 fails

The baseline transcript ends at the expected assertion. At tick 3, Save
still showed the index and scroll from the previous Load list. The fixed
path reads the current folder, opens Save at the top with no selected row
and shows the newly added save. Clicking that row confirms its exact path.
The test also verifies an unreadable folder, the original write error and
unchanged pending orders, Session bytes and protected files.

The visual proof uses the actual shared compositor with authored input and
an asset-independent Session. To reproduce it, run this test on the fixed
source.

```sh
OPENYR_SAVE_CATALOG_PROOF=.tmp/fixed cargo test -p yr-app --bin openyr --locked failed_quicksave_refreshes_the_save_editor_catalog -- --nocapture
```
