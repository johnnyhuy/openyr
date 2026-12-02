# Saved-match list entry

The images come from native input handlers and the shared compositor at
1280x800. The EB1 captures use the retail pause skin and a real tick-1 save.
The before image uses the parent source with the new regression added. It
still lists the old path after a rename. The after image shows the added and
renamed files. Delete confirms the exact surviving path, and Save shows the
renamed file. The EB1 checks compare complete match and file bytes.

The two front frames use a synthetic catalog and the fallback skin. The
directory is replaced by a regular file to reproduce the error. When the
directory is restored, retrying from the menu shows the new file and reaches
the matching confirmation. The recordings retain command output and exit
status. The original RGBA pixels were preserved during PNG compression.

Reproduce from the tested source tree with a retail install configured.

```sh
export OPENYR_GAMEDIR=/workspace/game-data/RA2
export OPENYR_MENU_PROOF="$PWD/.tmp/retail"
export OPENYR_SAVE_IDENTITY_PROOF="$PWD/.tmp/fallback"
script -qec 'cargo test -p yr-app --bin openyr --locked menu_flow::tests::save_identity -- --nocapture' .tmp/after.typescript
```

## Live Linux window

Frames 00 through 05 are 1280x800 captures of the running Winit window on Xorg.
XTest sends the menu keys. The sequence opens the original list, changes the
files while paused, reopens the list and confirms the renamed path. The
script then replaces the save directory with a file, captures the error and
restores a readable directory. The final confirmation shows the recovered
filename. All three surviving files retained identical save bytes. Capture
timestamps and image digests are in live-receipt.json.

Use the Xorg configuration and live script from this directory. The script
starts and stops its own Xorg display. Run the app and capture in the same
Linux task session with local socket access.

```sh
python3 scripts/proof_build.py build --output .tmp/runtime-549
cp /path/to/proof/check-save-lists-live.py /path/to/proof/save-lists-xorg.conf .tmp/
script -qec 'python3 .tmp/check-save-lists-live.py' .tmp/live.typescript
```
