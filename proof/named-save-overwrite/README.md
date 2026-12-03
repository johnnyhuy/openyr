# Named-save overwrite recovery

The three 640x480 frames come from the app compositor during the targeted
native input and filesystem regression on Linux. The session, map content and
save files are authored fixtures. The app draws its fallback menu because no
retail install was available.

1. Yes rejects a removed overwrite target and displays a diagnostic.
2. Escape opens Save with the refreshed catalog and no stale selection or name.
3. A fresh confirmation successfully overwrites a restored regular file.

The JSON next to each frame records the page, selection, and simulation tick
and hash. The terminal record also covers a directory and a Unix symlink
replacing the same destination, exact encoded match bytes, preservation of
the quicksave, and a queued command. The baseline recording uses the new
assertion against the old handler and shows that Yes recreated a removed
file and incorrectly reported success. Exit 101 is expected for that run.

See the PR for commands and the tested commit. This is a shared-compositor
exercise with real temporary filesystem entries. Retail and live desktop
verification remain outstanding.
