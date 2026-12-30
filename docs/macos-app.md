# macOS app

Run `./scripts/package-macos.sh` from the checkout to build a native app for
the current Mac. The result is `target/OpenYR.app`; double-click it in Finder
or run `open target/OpenYR.app`. You can move the app to Applications. It does
not depend on the checkout or its working directory after packaging.

The bundle contains the release executable, a native log launcher, its
`Info.plist` and the GPL licence. No EA assets are copied. The script uses
ad-hoc signing by default. The bundle layout follows
[Apple's bundle structure](https://developer.apple.com/library/archive/documentation/CoreFoundation/Conceptual/CFBundles/BundleTypes/BundleTypes.html).

## Preparing a download

Run `./scripts/package-macos.sh --archive` to ZIP an ad-hoc signed app for
local testing. The script writes to `dist` inside the Cargo target directory
by default (`target/dist` if `CARGO_TARGET_DIR` is unset). Pass a directory
after `--archive` to choose another destination. For version 0.1.0 on Apple
Silicon the output is `OpenYR-0.1.0-macos-arm64.zip`. The script reads the
architecture from the executable and packages a fresh `OpenYR.app`. Each ZIP
build compiles the engine and launcher in a private Cargo target and build
directory to avoid reusing executables from another worktree (#1482). The
script removes that directory on success or failure. Local app builds continue
to use the regular Cargo target.

Run `mise run test:package` on macOS to build and extract a temporary ZIP.
The check verifies the extracted signature, engine-only file list, licence,
version and the architecture of both Mach-O executables. It runs the extracted
engine and launcher with `--help` from outside the checkout and without game
data. The launcher check exercises argument forwarding, log rotation and
startup when the log directory is unavailable. CI runs the same check on
Intel macOS.

Pixels 0.17 uses wgpu 29's Metal backend via `objc2-metal` (#1509).
Check the locked Apple Silicon or Intel dependency tree with
`cargo tree --locked --target aarch64-apple-darwin -p yr-app` or
`cargo tree --locked --target x86_64-apple-darwin -p yr-app`. The app
installs its drawable-reporting `CAMetalLayer` before creating the Pixels
surface. The backend takes that existing layer from the AppKit view.
Other platforms use Pixels 0.15. In a Linux Xorg test with software
OpenGL, Pixels 0.17 could not find an adapter for the window (#1651).
Hosted Intel macOS presented the authored startup dialog through Metal.
Live retail match timing remains open in #1645.

The first planned download is a single-architecture ZIP for Apple Silicon.
The packager also names native Intel builds `macos-x86_64`. Advertise Intel
support once the downloaded build has passed the same checks on an Intel Mac.

For distribution, the release owner needs an Apple Developer Program team,
its Developer ID Application signing identity and access to Apple's notary
service through `notarytool`. Use the full certificate name from the
login keychain and a separate output directory to avoid replacing a local ZIP.

```sh
./scripts/package-macos.sh --archive --sign 'Developer ID Application: Example (TEAMID)' target/signed
```

The script signs the engine and then the app (including the launcher) with
hardened runtime and secure timestamps. Timestamping needs network access.
Signing or verification failure stops the build before replacing the ZIP.
A previous ZIP may still exist. Check the exit status before continuing.

Submit the resulting ZIP
for notarisation, staple the ticket to the app and recreate the ZIP with
`ditto -c -k --keepParent`. Make the corresponding GPL source for the exact
build available alongside the download. [Apple's distribution guide](https://developer.apple.com/documentation/xcode/packaging-mac-software-for-distribution), [Apple's notarisation workflow](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow).

Before publishing, download the signed ZIP on a Mac of each advertised
architecture. Extract it and open the app in Finder with Gatekeeper enabled.
Start a skirmish with a standard retail install, then test the folder picker
with an install outside the standard location. Relaunch to check that OpenYR
remembers the selected path. Publish the game-data and launch steps with the
download.

## Starting a match

No arguments opens the animated native main menu. Single Player offers saved
matches or the supported EB1.MMX skirmish setup. OpenYR looks for game data in
this order:

1. `OPENYR_GAMEDIR`, when set. An invalid explicit override is an error.
2. The folder remembered in
   `~/Library/Application Support/OpenYR/game-directory.json`.
3. `~/Games/RA2YR/prefix/drive_c/Westwood/RA2`.
4. A macOS folder chooser, only for a launch with no arguments.

Discovery and both folder pickers use the actual asset VFS to validate
`ra2.mix` and `ra2md.mix` (#364, #658). Both archives must resolve as
nonempty regular loose files and parse as nonempty MIX archives. Lookup
ignores filename case. Symlink-only archives and ambiguous nonempty loose
names fail validation, as do missing, empty, malformed and truncated
archives. An invalid remembered or standard folder falls through to the
next discovery step. An invalid `OPENYR_GAMEDIR` reports the supplied path
and the validation error.

A valid folder selected in the chooser is remembered as a JSON path string.
Front Controls enables Game data folder on macOS. On other platforms the
button is disabled and Controls points to the `OPENYR_GAMEDIR` launch
override (#1682).
Delete that preference to choose again if the install is outside the standard
location. Cancel exits normally. Validation failures preserve the preference.
Authored Linux fixtures check fallback and retry with mixed-case filenames.
Container validation runs before the app looks for individual rules, art,
map and audio assets.

The picker uses the standard
[AppleScript folder command and cancellation handling](https://developer.apple.com/library/archive/documentation/AppleScript/Conceptual/AppleScriptLangGuide/reference/ASLR_cmds.html).

Remembering the folder uses the same exclusive sibling replacement as interface
preferences (#362). At most 32 process/serial candidates are attempted with
`create_new`; occupied files, directories and symlinks are skipped. The owned
file is written and synced before rename, and removed on publication failure.
Legacy `game-directory.<pid>.tmp` siblings are left untouched. Existing JSON
path strings and the 16 KiB read limit are unchanged. Discovery reads through
the shared regular-file preference reader (#660). A nonregular preference
falls through to the standard install. Linux scratch-file tests
verify occupied file and Unix symlink-target preservation, failed publication,
cleanup and retry. They do not establish native macOS chooser behavior or safety
against a concurrent actor who can replace entries in the containing directory.

The app shows a native alert if startup fails, including invalid data or
display initialization errors. Audio failures keep the existing silent-match
fallback. Finder launches write `~/Library/Logs/OpenYR/openyr.log`; the previous
launch is kept as `previous.log`. CLI launches keep their usual terminal output.

## Command-line compatibility

An explicit game directory bypasses discovery, and an omitted map defaults
to EB1.MMX. Existing directory/map/scale commands remain supported. Flags
alone use the discovered folder and default map without opening any picker,
so headless jobs fail promptly if data is missing:

```sh
cargo run --release -- --frames /tmp/openyr-proof 300 900 1500 3000
cargo run --release -- "/path/to/RA2" --ticks 900 --save /tmp/match.oyrsave
cargo run --release -- "/path/to/RA2" EB1.MMX --load /tmp/match.oyrsave
cargo run --release -- --help
```

Help does not search for data or open a window. `CARGO` and `CARGO_TARGET_DIR`
are supported by the packaging script; its optional first argument selects
the output app path. It packages the host release build and requires macOS.
