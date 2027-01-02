# OpenYR

[![CI](https://github.com/johnnyhuy/openyr/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/johnnyhuy/openyr/actions/workflows/ci.yml)

A native Rust rewrite of **Command & Conquer: Red Alert 2: Yuri's Revenge**,
with macOS as the primary target. OpenYR reads data from your legally owned game
install. It is a pre-alpha playable sandbox; full game and visual parity are
still in progress.

[Project website](https://johnnyhuy.github.io/openyr/) / [Source ZIP](https://github.com/johnnyhuy/openyr/archive/refs/heads/main.zip)

## Gameplay

| Feature | Gameplay |
| --- | --- |
| Production and placement | <img src="https://raw.githubusercontent.com/johnnyhuy/openyr/de23c15a4b438357fb6db4a1291efaf8d74bf102/proof/retail-regressions/placement.gif" alt="OpenYR building and placing a power plant while units move on EB1" width="400"><br>Power plant construction and placement, unit queues, and moving forces on EB1. |
| Battlefield assault | <img src="https://raw.githubusercontent.com/johnnyhuy/openyr/de23c15a4b438357fb6db4a1291efaf8d74bf102/proof/retail-regressions/assault.gif" alt="OpenYR units assaulting the enemy base with vehicle production active" width="400"><br>Attack-move orders, tank combat and active vehicle production. |

[Watch the complete 3 minute 20 second gameplay recording with audio](https://raw.githubusercontent.com/johnnyhuy/openyr/de23c15a4b438357fb6db4a1291efaf8d74bf102/proof/retail-regressions/full-session.mp4).
Captured on macOS from native OpenYR using scripted headless playback through the
same compositor as the window. It retains every tick from 2 through 3000 at 15 fps;
the GIFs show ticks 500-619 and 1400-1579. This is gameplay output, not an interactive
desktop recording or evidence of original-game timing. [Capture sources, build
receipts and limits](docs/demos.md) identify the source versions and exact media.

| System | Implemented behavior |
| --- | --- |
| Selection and orders | Click/box selection, control groups, attack-move, contextual cursors, target brackets and order feedback. |
| Combat and economy | Deterministic movement, weapon damage, harvesting, owner credits and basic skirmish AI. |
| Production and structures | Unit/building queues, hold/resume/cancel, READY placement, repair and sell. |
| Sidebar | Retail cameos, per-category scrolling, powered radar and a live power meter. |
| Audio | Theme music, unit voices, weapon reports, EVA, mute and device recovery. |
| Saves | Compatibility checks, atomic writes, saved setup restoration and visible success/error feedback. |

## Menus and match setup

| Feature | In game | Preview |
| --- | --- | --- |
| Main menu | Animated retail shell, Single Player, settings and return from a match. | <img src="https://raw.githubusercontent.com/johnnyhuy/openyr/1d3c9840cfa1293881ee093db9aec3e72a253235/proof/readme-features/main-menu.gif" alt="Animated OpenYR main menu" width="320"> |
| Skirmish setup | Installed map catalog, two participants, nine Allied/Soviet countries, colors, start positions, teams, credits, starting units and speed. | <img src="https://raw.githubusercontent.com/johnnyhuy/openyr/c7deba4c12ab133026c00570e4a2c78d7fa3fa65/proof/native-demo/skirmish.png" alt="Skirmish player and map setup" width="320"> |
| Match loading | Country artwork, selected-map preview, progress and cancellation before entering the battlefield. | <img src="https://raw.githubusercontent.com/johnnyhuy/openyr/1d3c9840cfa1293881ee093db9aec3e72a253235/proof/readme-features/loading.gif" alt="Skirmish setup, country loading screen and match entry" width="320"> |
| Saved matches | Named save/load/delete, F5/F9, overwrite confirmation, recovery and Ctrl/Command+A name editing. | <img src="https://raw.githubusercontent.com/johnnyhuy/openyr/1d3c9840cfa1293881ee093db9aec3e72a253235/proof/readme-features/save-name.gif" alt="Selecting and replacing a save name, then saving the match" width="320"> |

Superweapon activation, country special abilities, broader game modes, original
AI and remaining effects are unfinished. Original animation timing and physical
Mac/Retina input verification also remain open. EB1.MMX is the main regression
map; addon and roguelite work follow the core playable baseline. See the
[roadmap](docs/roadmap.md) and [menu observations](docs/formats/front-menu.md).

## Build and launch

Use [mise](https://mise.jdx.dev/getting-started.html) to install the project tools.
Rust follows `rust-toolchain.toml` (stable with `rustfmt`, `clippy` and LLVM tools);
`mise.toml` defines the development tasks and selects Python 3.13, Ruff,
ShellCheck and actionlint. Git is also required. Linux contributors also need
`pkg-config` and ALSA development headers, such as `libasound2-dev` on Debian/Ubuntu.
A desktop display is needed for the interactive window; headless runs can use
`--ticks` or `--frames`.

```sh
mise trust
mise install
mise run build
OPENYR_GAMEDIR="/path/to/RA2" mise run run
```

Launch without game arguments to open the main menu. `OPENYR_GAMEDIR` selects
an install explicitly. On macOS, OpenYR also discovers the usual
`~/Games/RA2YR/prefix/drive_c/Westwood/RA2` location or offers a folder picker and
remembers your choice. Select the game-data folder containing the MIX archives,
not the Windows executable. See [game-data discovery and packaging](docs/macos-app.md).

On macOS, build a Finder-launchable app:

```sh
mise run package
open target/OpenYR.app
```

For later launches, double-click the app. Its package contains the engine and
launcher; it reads your game data from the selected install.

Start the EB1 sandbox directly with explicit arguments:

```sh
mise run run -- "/path/to/RA2" EB1.MMX
```

The workspace defaults to `yr-app`. Use `-p mix-dump` for asset inspection or
`-p sim-bench` for the simulation benchmark.

## Controls and saved matches

| Input | Action |
| --- | --- |
| Left-click / drag | Select units or box-select; click a destination/target to order selected units |
| Right-click | Cancel the current mode or selection |
| Right-drag / arrow keys | Pan the camera |
| Mouse wheel | Zoom the world; scroll lists/sidebar where applicable |
| Ctrl+1-9, 0 / 1-9, 0 | Assign / recall a team; Shift+number adds it, double recall centers the camera |
| A, then click / Ctrl+Shift+click | Attack-move |
| T | Expand selection to visible owned units of matching types |
| P | Select all living owned units across the battlefield |
| N | Select and center the next owned unit in creation order |
| F | Toggle camera follow for a selected owned unit |
| H | Center the camera on an owned construction yard |
| S / Ctrl+H | Stop / harvest with eligible selected units |
| G / Ctrl+Alt+click | Guard where the selected units are / a place, unit or building |
| X / C | Scatter the selected units / let the infantry cheer |
| Ctrl+F1-F4 / F1-F4 | Store / show a camera place |
| Space | Show the latest radar mark, then older ones |
| D | Deploy selected mobile construction vehicles on clear ground |
| Q / W / E / R | Structures / defences / infantry / vehicles tab |
| K / L | Repair / sell mode |
| M | Toggle mute |
| Escape | Cancel an active command, then open Pause |
| F5 / F9 | Save / confirm loading the active quicksave target |
| Ctrl+A / Command+A in name fields | Select the whole save/player name for replacement |

Command-modified keys do not issue match commands; menu name fields retain Command+A.

Left-click a sidebar item to build, resume held work or pick up a READY structure.
Right-click holds production; a second right-click cancels it. Menus pause the
simulation without catch-up on resume. Tab selects controls, and arrows navigate
saved-match lists. Edge scrolling is optional in Controls.

Pause provides named saves, load/delete, restart and return to Main Menu.
Saved matches are also available from Single Player. The default F5/F9 file is
`~/Library/Application Support/OpenYR/quicksave.oyrsave`; loading a named match
makes that file the new target. A successful fresh front-menu Start uses
`quicksave.oyrsave` in the current save folder, protecting the earlier named slot.
In-match restart retains its active target. Successful menu loads confirm the save
name and restored tick. Failures retain the current match with a recovery route.

```sh
mise run run -- "/path/to/RA2" EB1.MMX --ticks 900 --save /tmp/match.oyrsave
mise run run -- "/path/to/RA2" EB1.MMX --load /tmp/match.oyrsave --ticks 3000
mise run run -- "/path/to/RA2" EB1.MMX --load /tmp/match.oyrsave
```

Ticks are absolute: the second command resumes the saved state through tick 3000.
`--save` without ticks writes the starting state headlessly. Explicit CLI launches
bypass the front menu. Keep saves outside Git because they contain retail-derived
data. See [save compatibility](docs/formats/save.md), [menu behavior](docs/formats/menus.md)
and [team controls](docs/control-groups.md).

Add `--free-for-all` to an explicit launch to start one human and two computer
opponents. The map needs at least three distinct passable starting positions.
Saved free-for-all matches resume with `--load`.

## Development and proof

Choose one command for the checks you need. Each row includes the previous one.

| Command | Checks |
| --- | --- |
| `mise run lint` | Rust formatting, all-target Clippy with warnings denied, simulation boundaries, gameplay register, Python, shell and GitHub Actions |
| `mise run check` | Adds proof, signing, gameplay and observation helper tests and one locked Rust workspace run |
| `mise run ci` | Adds the Win32 helper build in a disposable prefix and verification of the extracted macOS ZIP. The required macOS `test` job runs this command. |

Use `mise tasks` to find individual checks. For example, after editing
[`docs/gameplay.toml`](docs/gameplay.toml), run `mise run lint:gameplay` to check
references and Cargo targets, then `mise run test:combat` for a combat change.
The group runs the test on its declared target. The workspace run checks that
each registered name passed exactly once. To run a tool directly, use
`mise exec -- cargo ...` or activate mise in your shell. Keep local paths
and credentials out of the shared configuration.

Retail tests use `~/Games/RA2YR/prefix/drive_c/Westwood/RA2` when available and
self-skip without it. CI checks the code on macOS without retail data; that is
separate from physical Mac, Retina or audio-device verification.

For runtime proof, commit your source and use a new isolated output directory:

```sh
mise run proof:build -- --output .tmp/proof-build-001
mise run proof:run -- --receipt .tmp/proof-build-001/receipt.json -- \
  "/path/to/RA2" EB1.MMX --frames /tmp/openyr-proof 300 900 1500
```

The helper records source and executable hashes and refuses changed artifacts.
This avoids stale executables from shared Cargo target directories. Frame exports
include PNGs, `audio.wav` and `audio-cues.tsv`; keep retail-derived outputs outside
Git. [Runtime proof instructions](docs/runtime-proof.md) and [contributor rules](AGENTS.md)
cover verification and publishing evidence. Look in each pull request's
**Artifacts** tab for the CI result and the contributor's verification report.
Check the commit before relying on screenshots or measurements.

Inspect your own assets with `mix-dump`:

```sh
mise exec -- cargo run --locked -p mix-dump -- list "/path/to/RA2/langmd.mix"
mise exec -- cargo run --locked -p mix-dump -- rules "/path/to/RA2" NukeSpecial
mise exec -- cargo run --release --locked -p mix-dump -- scan /path/to/RA2/*.mix
```

## Repository layout

| Path | Purpose |
| --- | --- |
| `crates/yr-formats` | Bounded format parsing |
| `crates/yr-assets` | Game-install VFS and archive lookup |
| `crates/yr-rules` | Typed rules and supporting game data |
| `crates/yr-sim` | Deterministic integer simulation |
| `crates/yr-render` | Retail map and object rendering |
| `crates/yr-app` | Native window, menus, input, audio and match flow |
| `tools/` | Inspection and simulation tools |
| `docs/` | Architecture, roadmap, format observations and research |

## License and game content

OpenYR is an independent, unofficial project, unaffiliated with and not endorsed
by Electronic Arts or Westwood Studios. Red Alert 2 and Yuri's Revenge were not
part of EA's 2025 source-code release. This project implements a new native
engine; it does not distribute the original game's source or executable code.

| Part | License and ownership |
| --- | --- |
| OpenYR engine | [GNU GPLv3](LICENSE). The engine's source license does not grant rights to the original game content. |
| Game data | Original artwork, music, voices, maps, rules and other retail files remain the property of their respective rights holders. Supply your own legally owned install; these files are not bundled. |
| Screenshots and GIFs | Illustrations of OpenYR using retail data, hosted separately from the merged source tree. Depicted game content retains its original ownership and is not relicensed under the engine's GPL. |
| Implementation method | Clean-room work based on documented asset formats and public behavior observations. No original executable implementation or process-memory copying, and no transplanted code from YRpp, Phobos, Ares or XCC. |

The project takes other C&C reimplementations as engineering precedents, not as
permission from a rights holder. See the [legal context and precedents](docs/legal.md),
[dependency licenses](docs/third-party.md), [architecture](docs/architecture.md)
and [capture provenance](docs/demos.md).
