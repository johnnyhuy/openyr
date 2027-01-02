# Unit teams

The original [Yuri's Revenge manual](https://gamepedia.cursecdn.com/cnc_gamepedia_en/8/8e/Red_Alert_2_-_Yuri%27s_Revenge_-_English.pdf),
printed page 3, documents Ctrl+1-9 to create teams, 1-9 to select them and
two presses to center the tactical map. OpenYR routes these keys through its
live match handler. Recall uses the existing selection audio, markers and
world-order resolver.

A tenth team is on 0. The manual names nine. ModEnc gives
[`TeamSelect_x`](https://modenc2.markjfox.net/TeamSelect) in the keyboard file
of the original ten, with `48 + (x mod 10)` as the default keys, which puts
the tenth on 0.

Ctrl+number assigns the selected player units to that team. Each unit has
one number. Moving a unit to another team leaves the rest of its old team
together. Assigning with no units selected clears that number.

A number selects that team's surviving player units on the field. Plain
recall clears the previous selection even if nobody is available. Shift
adds the available members and leaves the selection alone if there are
none. People inside a building or vehicle keep their number. They cannot
receive orders or affect camera centring until they come out.

Two deliberate presses within 400 milliseconds centre the world viewport
on the bounding box of the selected units' drawn ground positions. Terrain
height, zoom and sidebar width are included. Holding the key does not
repeatedly select or centre the team. The interval, bounding box and
three-second notice are native choices.

The top-left feedback uses the installed GAME.FNT and framebuffer coordinates,
independent of world zoom. It fits inside the world viewport. Recall and
assignment cancel pending mouse gestures, placement, repair/sell and
attack-move mode so releasing a previous gesture cannot issue an order.
Changing selection, other command keys, menu entry or focus loss interrupts
double-press detection and dismisses feedback. Pause and focus loss preserve
the teams. Menu keys never assign or recall teams. Teams reset on successful
match replacement, restart, load or return to the front menu; a failed or
cancelled load preserves them with the retained match. Team selections are
UI state and do not change simulation hashes, RNG or match saves.

Synthetic tests run without retail data and cover all ten slots, replacement,
additive recall, ownership/death pruning, empty teams and double-press timing.
The retail application test drives the shared handler and compositor on EB1,
checks command eligibility and full save-byte invariance, guards OS repeat,
modal input and focus loss, and checks centering at zoom 0.25, 1 and 4.
`OPENYR_GAMEDIR` selects the retail install (#528). An invalid explicit path
fails the test. With the variable unset, the standard home install is optional.
`OPENYR_GROUP_PROOF=<external-dir>` exports those frames and their tick,
selection, feedback and state hash. No game art is committed. These captures
exercise the same handlers and compositor as the window; physical macOS
keyboard delivery and Retina exercise remain in #97.

## Team recall in the field (#1133, #1134, #1135)

In two private offline skirmishes I used the number row, switched away
from the team under test, then checked the numbered marks and selection
bars. I left the camera still during each sequence.

| Action | What I saw |
| --- | --- |
| Assign two people to 1, send both into a two-place office and press 2 | The person outside in team 2 was selected. Pressing 1 cleared that selection. |
| Empty the office, press 2 and then 1 | Both people who came out showed 1. |
| Assign those two to 3, select 2 and press 1 | Nobody stayed selected. Pressing 3 selected both. |
| Assign two people to 5 and board one in a single-seat vehicle | Pressing 5 selected only the person outside. After unloading, 5 selected both. |
| Assign one of those two to 6 | Pressing 5 selected the other person. Shift+9 with 9 unused kept team 6 selected. Shift+5 added the other person. |
| Clear selection, press Ctrl+5 and then 5 | Nobody was selected. Team 6 still worked. |

I saw the number to the left of the health strip on selected units and
when hovering over a team member after deselection. OpenYR draws a
fixed-size label with its own bitmap font. It shares the strip's anchor
and clips at the edge of the world viewport. The label does not change
which object a click hits. Its exact size and colours are native choices.

## Visible type selection

The public [Red Alert 2 manual, Basic Keyboard Functions, printed page 1](https://static.wikia.nocookie.net/cnc_gamepedia_en/images/3/3b/CCUC-RA2-pcMANOLeUS.pdf/revision/latest)
maps `T` to Type select. OpenYR now handles a deliberate T during an ongoing
match (#316). It expands the living owned types represented in the current
selection to matching living owned units whose drawn ground anchors are inside
the world viewport. It uses the same terrain-height projection and half-open
right/bottom bounds as box selection, excluding the sidebar. Already-selected
living owned units remain selected even when offscreen; invalid, dead and
nonowned IDs are pruned. Mixed selections expand all represented kind IDs.

T cancels old pointer gestures, placement, repair/sell and attack-move modes,
interrupts team-recall timing and shows a short unit-count notice through the
existing two-second feedback channel. An empty eligible selection shows a
request to select a unit. Queued valid commands, assigned teams, camera, sim
hashes and save bytes are not changed. A changed nonempty selection uses the
existing selection-audio route. OS repeats, synthetic/unfocused events, tracked
Shift/Control/Command chords, menus and ended matches cannot perform this action.
Save/Skirmish editors still receive ordinary text T events through menu routing.

The manual also documents the double press: one press selects the units on
screen of the same type, and a double press selects them across the
battlefield. OpenYR follows that split. A second deliberate T within
400 milliseconds (the team double-press window) expands the represented
living owned types to the whole map when the types and the selection still
match the first press exactly. A selection change through clicks, boxes,
team recall or right-click cancellation interrupts the window, as do focus
loss, menu input and match replacement. A third press inside the window
stays global; a press after the window expands the viewport again and
re-primes the double press.

The manual establishes the shortcut mapping and the screen/battlefield
split, not these detailed policies. The 400-millisecond window, the exact
type-and-selection match, retained offscreen seeds, mixed-type behavior,
notice wording/timing and audio triggering are native choices pending
original-game comparison. Full type-selection calibration remains in #97.
No original executable was run.

Authored Session checks cover three layouts at zoom 1, 2 and 4, plus sidebar
and bottom-edge geometry at zoom 0.25, 1 and 4. Native input/compositor checks
verify expansion, ownership/type filtering, retained offscreen seeds, stale-ID
pruning, gesture cleanup, pending-order preservation and unchanged Session bytes.
Double-press checks add whole-map expansion at two layouts, a third press
staying global, and viewport-only results after a selection change, focus
loss or an expired 400-millisecond window.
Retail sprite/cursor pixels, physical Mac/Retina input, selection audio and
original-game timing remain unverified without the install and native session.

## Consecutive type presses

The native type-selection window now ends on a fresh non-T key press, an
accepted Left/Right press, or finite nonzero wheel input routed to the world
or sidebar (#321). A fresh rejected Shift/Control/Command+T also ends the
previous plain-T sequence. For example T, H, T starts a new viewport expansion
after base navigation rather than adding offscreen matches from the old view.
Valid wheel attempts count even at a zoom/scroll limit.

T release, OS repeat, synthesized/unfocused key guards, rejected pointer input,
zero/nonfinite wheels and pointer motion alone do not become intervening
commands. Consecutive deliberate T presses still use the existing 400 ms window
and exact type/selection match. Previously selected offscreen seeds retain the
existing first-press policy. This changes only transient UI timing state;
selection submits no extra orders and preserves camera and Session bytes.

These are native interruption rules, not a claim about original timing or
physical input delivery. Regressions reproduce the old three-unit global
result for T, H, T and compare the fixed two-unit viewport result. Eighteen
key sequences, twelve accepted pointer/wheel cases, three modifier chords and
seven positive guard cases use authored Sessions and shared composition.
Logical 50/60 ms test timestamps control the second press/capture; they do not
measure original-game runtime. Retail and physical Mac/Retina checks remain open.

## Battlefield selection

The original [Yuri's Revenge manual, printed page 5](https://gamepedia.cursecdn.com/cnc_gamepedia_en/8/8e/Red_Alert_2_-_Yuri%27s_Revenge_-_English.pdf)
maps P to Select All, selecting all units on the battlefield. A deliberate
unmodified P now replaces selection with every living player-owned unit,
including supported harvesters, regardless of type, viewport or existing seeds
(#325). Buildings, enemy/neutral units, dead IDs and stale IDs are excluded.
An empty eligible set clears selection and displays `No units available`.
Otherwise the existing two-second notice channel shows a unit count, and a
changed nonempty selection uses the existing selection-audio route.

Like T/team selection, P cancels stale pointer gestures, placement, repair/sell
and attack-move. It interrupts team/type double-press timing while preserving
assigned teams, camera/zoom, pending commands and the complete encoded Session.
Old pointer releases cannot issue orders. Menu text input routes first; release,
repeat, synthesized/unfocused events, tracked Shift/Control/Command chords and
absent/ended matches do not invoke battlefield selection.

The manual establishes P and its battlefield scope. Detailed ownership/role
filters, mode/modifier/repeat policies, wording, notice lifetime and audio
triggering remain native choices pending controlled original-game comparison.
Authored Session regressions exercise nine size/zoom cases with mixed visible
and offscreen types, neutral/enemy/stale/dead/building IDs and a harvester;
twelve mode/gesture/team cases; twelve input guards; menu text; single/empty
feedback; and byte-exact Session invariance. `OPENYR_ALL_SELECTION_PROOF` with
`cargo test -p yr-app --bin openyr all_selection -- --nocapture` exports before/
after shared-compositor frames and state receipts without retail artwork.
Original role semantics, retail sprite/cursor pixels, physical Mac/Retina input
and selection audio remain unverified by these fixtures.

## Unsupported Command team chords

Fresh focused Command/Super+number input is consumed before team activation
(#327). This includes Command+Control, Command+Shift and their combination.
It cannot recall, add, replace or clear a team, center the camera, or cancel
pointer gestures and command modes. Selection, assigned membership, camera,
queued orders, simulation and encoded Session bytes are retained. The rejected
chord ends the previous recall window and clears its old team notice, so a
later plain number cannot complete an earlier pair. The dispatcher retains its
existing interruption of T timing on fresh non-T keys.

Release, repeat, synthesized/unfocused and menu guards run first; ignored
input does not become a fresh recall interruption. Plain numbers, Ctrl
assignment, Shift additive recall, ordinary double recall and menu number text
keep their existing behavior. This aligns native unsupported-modifier isolation
with T/P/category shortcuts; it does not establish original Command semantics
or physical macOS event delivery.

On unchanged production code, three authored regressions fail while the positive
classic-shortcut test passes. A controlled logical 50 ms second chord moves the
camera in the baseline but leaves it unchanged after the fix. Native dispatch
checks cover 108 layout/slot/chord combinations, nine empty-selection assignment
cases, all nine positive slots and three shared compositor camera cases. Full
encoded Sessions remain byte-exact. `OPENYR_TEAM_COMMAND_PROOF` with
`cargo test -p yr-app --bin openyr team_command -- --nocapture` exports frames
and receipts from authored Sessions without retail art. Original/retail,
physical Mac/Retina and audio-device checks remain open in #97/#98.

## Configured-frame team centering

Double recall now obtains its frame dimensions through `App::camera_size()`
(#328). A live Pixels texture still supplies its width and height; without
that surface the configured `frame_size` supplies them. The old no-surface
fallback always used 1280x800, shifting compact-frame centering toward the
sidebar or outside the frame. The centering formula still places the projected
team bounding midpoint at the world viewport center, excluding sidebar width
and dividing by map zoom.

For anchor (600,320) at zoom 1, the raw camera request is (364,80) at 640x480,
(284,20) at 800x600 and the unchanged (44,-80) at 1280x800. These are requests
before the existing redraw constraint; this fix does not add a clamp or change
the raster-bounds policy documented in `docs/camera-input.md`. Selection,
assigned teams, queued orders, zoom and complete Session bytes are preserved.

Authored regressions check the projected midpoint in screen coordinates for
162 size/zoom/single-or-mixed/slot combinations. A default-size positive case
retains the old coordinates, and three shared resize/recall/compositor cases
exercise configured sizes without a Pixels surface. On unchanged production
code the two compact-frame regressions fail while the default case passes.
`OPENYR_TEAM_CENTERING_PROOF` with `cargo test -p yr-app --bin openyr
team_centering -- --nocapture` exports authored fallback frames and state
receipts. Logical 50 ms double-recall timestamps control these tests; they are
not original timing measurements. The live-texture lookup is retained by the
shared helper, but physical window/Retina delivery, retail reconstruction and
original centering/bounds calibration remain unverified here under #97/#98.

## Next unit in creation order

The original [Yuri's Revenge manual, printed page 5](https://gamepedia.cursecdn.com/cnc_gamepedia_en/8/8e/Red_Alert_2_-_Yuri%27s_Revenge_-_English.pdf)
maps N to Next Unit, selecting the next unit in creation order. A deliberate
unmodified N now selects one living owned unit at a time, using ascending stable
simulation IDs (#333). It includes supported harvesters and offscreen units;
buildings, enemy/neutral/dead and stale IDs are ineligible. The next eligible ID
after the greatest currently selected eligible ID is chosen, wrapping to the
first. If the selection has no eligible unit, navigation starts at the first.
No separate cursor or history is persisted, and an empty eligible world clears
selection with `No units available` feedback.

The chosen unit uses the shared projected-ground camera centering and existing
raster constraint, preserving zoom. A two-second `Next unit (position/count)`
notice and existing changed-selection audio identify the result. Successful N
cancels old pointer gestures, placement, repair/sell and attack-move, and ends
team/type press timing. Assigned teams, READY work, pending orders, simulation
and complete Session bytes remain intact; old pointer releases cannot order or
clear the newly selected unit. Release/repeat, focus/synthetic, tracked modifier,
menu and absent/ended-match guards retain normal text editing and routing.

The manual establishes the key and creation-order direction. Stable-ID ordering,
ownership/role filtering, mixed/empty/wrap rules, bounded camera navigation,
cleanup/modifier policy, notice and audio triggering are native choices pending
original-game comparison. M remains the current native mute binding; reverse or
selection-history navigation is outside this slice. No simulation/save field or
encoding version changes.

Authored Session tests cover nine size/zoom sequences, exact projected centers
and a bottom-bound clamp, mixed/ineligible seeds, offscreen harvesters, wrap,
single/empty worlds, twelve mode/gesture/READY/team cases and twelve guards.
Complete encoded Session bytes remain exact. `OPENYR_NEXT_UNIT_PROOF` with
`cargo test -p yr-app --bin openyr next_unit -- --nocapture` exports actual
shared-dispatch/compositor frames and state receipts at zoom 1. These use
fallback art, not retail sprites/cursors. Original calibration, physical
Mac/Retina input and audio-device checks remain open under #97/#98.
