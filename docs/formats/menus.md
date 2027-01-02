# In-match menus

The native pause flow uses art and strings from the user's retail install.
No decoded artwork, fonts or CSF strings are distributed in the repository.
This is the in-match part of #96, tracked by #108. It does not implement the
animated main menu or skirmish setup.

## Asset observations

These entries were decoded from the Allied `SIDEC01.MIX` in the local retail
install on 2026-10-31. The archive scope matters because other sides reuse
names and IDs.

| Entry | Canvas | Frames | Palette |
| --- | --- | --- | --- |
| `BKGDSM.SHP` | 472x448 | 1 | scoped `UIBKGD.PAL` |
| `BKGDMD.SHP` | 632x568 | 1 | scoped `UIBKGD.PAL` |
| `BKGDLG.SHP` | 856x736 | 1 | scoped `UIBKGD.PAL` |
| ID `2f43f08b`, unresolved filename | 125x25 | 3 | scoped `SIDEBAR.PAL` |
| ID `d508c1a4`, unresolved filename | 856x32 | 1 | scoped `SIDEBAR.PAL` |

The first three are the blue eagle plates for 640x480, 800x600 and 1024x768
menus. The remaining 168 pixels are the sidebar; the bottom 32 pixels hold
the status strip. The sidebar reuses `CREDITS`, `TOP`, `RADAR`, `SIDE1`, `SIDE2`,
`SIDE3` and the blank tab frames. Source indices use zero as transparency.
The dialog and control palettes differ. Applying `SIDEBAR.PAL` to the eagle
plate produces incorrect colors.

The Yuri `SIDEC02MD.MIX` in `RA2MD.MIX` holds seven entries, all now
hash-resolved in the name database. Its background plates follow the
Allied pattern with a `Y` suffix, via `BKGDSMY.SHP` (472x448),
`BKGDMDY.SHP` (632x568) and `BKGDLGY.SHP` (856x736). Its radar sheet is
`RADARY.SHP` (168x110, 33 frames), with palettes `UIBKGDY.PAL` and
`RADARYURI.PAL`, plus the shared `KEY.INI` key file. The contributed retail run
reported that every SHP frame decoded and both palettes parsed; the optional
retail corpus test retains those checks. The native pause menu chooses the
plate by framebuffer size and uses the Yuri radar's first frame when the
active player is Yuri (#734). The plate and radar use their own palettes,
and either may fall back independently when absent. Shared menu controls
and any other sidebar trim still use the existing pause art.

`GAME.FNT` supplies glyphs; `RA2MD.CSF` supplies available labels and tooltips.
Native flow and error messages use short fallback text. Optional assets with
unexpected canvas/frame counts are rejected before allocating decoded canvases.
The background plates and sidebar art load independently through their scoped
palettes (#683). When one palette is unavailable, the other group still draws
and the affected region uses the plain fallback.

The source backgrounds and button RGBA are checked against independently decoded
SHP indices and their scoped palettes. A rendered pause frame also checks
uncovered eagle pixels and the control bevel. This proves source-pixel fidelity,
not complete original screen parity.

The scoped palette and font-backed compositor checks use `OPENYR_GAMEDIR`
when set (#467). They cover the pause frame, save-name suffix and selection,
confirmation filenames in both skins, and complete scrollable diagnostics.
An invalid configured directory or missing required source data fails the check.
The standard home install remains optional when the variable is unset.

[DeeZeL's pause-menu asset guide](https://generals.projectperfectmod.com/newpausemenu/)
identifies the three background names and resolution families. A
[Cupshadow mod recording thumbnail](https://odysee.com/@Cupshadow:f/red-alert-2-flipped-missions-allied-10:4)
shows the retained pause layout: eagle over the map area, vertical controls
below the radar, resume near the bottom and status text below the eagle.
That mod image is a qualitative layout reference, not an unmodified oracle.
Only asset facts and observed layout informed this implementation.

## Native presentation policy

The renderer picks the largest authored canvas that fits, centers it, and
scales down only if the surface is smaller than 640x480. At the current
1280x800 framebuffer, the 1024x768 menu starts at (128,16). World zoom does
not scale menu art. Rendering and hit testing share the same transform.

The right controls begin at local (world width + 23,228), with 25-pixel rows.
Resume and Back occupy the row 65 pixels above the canvas bottom. The native
keyboard focus underline, save-slot list, deletion page, confirmations,
controls, loading and result screens are provisional. Control frames use 0
for idle, 1 while held under the pointer and 2 for hover. Dragging off a held
control restores idle art. Re-entering before release restores pressed art
(#1171). Original frame semantics, widescreen layout, non-Allied skins and
timing still need calibration.

The noncombat shell and `ra2ts_l.bik` main-menu movie now have their own
[front-menu flow](front-menu.md). The pause eagle is not used as a substitute.

## Match flow

Escape cancels repair, sell, placement or attack-move first. Otherwise it opens
Pause. Opening a modal clears held input actions, Shift/Control and pointer
gestures while preserving selection. Alt/Option and Command/Super remain
tracked while held (#490). Map orders, camera scrolling and world hotkeys do not
receive modal input. Left press/release must hit the same enabled control;
focus loss clears the pending press. Tab selects controls. On Load, arrows
select slots and scroll the list. Save accepts a bounded filename component.
Right-click and Escape return, decline a confirmation or resume as appropriate.
A match that kept counts ends on the
[score screen](front-menu.md#screen-after-a-match-1923). An older one ends on a
Won or Lost card with Restart, Main Menu and Quit.

Visible menus stop sim ticks. Every transition clears elapsed-time accumulation;
resuming starts a fresh clock without replaying paused wall time. Drawing does
not mutate the simulation. Music may continue while the match is paused.

The native window opens the result at the first decisive tick (#553).
A delayed redraw discards any remaining accumulated time as soon as that tick
finishes. Loading a save with a recorded outcome opens the result before the
window advances it. An ongoing match still catches up normally. Headless
commands still advance to their requested ticks.

F5 uses the same input cleanup as normal menu entry when either its save result
or an error opens a message (#237). Placement, repair/sell and attack-move modes,
held modifiers, pointer gestures and transient team-recall feedback are cancelled.
Selection, assigned teams and already-queued valid commands remain intact. A
failed save retains its previous quicksave target. Dismissing the result cannot
reactivate a mode or turn an earlier button release into a new order. This is
native modal-isolation behavior, not a claim about original-game shortcuts.

A failed F5 prepares the current Save catalog before showing the write error
(#584). Back opens the refreshed editor at the top with no selected row.
If the folder also cannot be read, the editor opens with an empty catalog
and the diagnostic still reports the write failure. A failed named save
retains its existing editor recovery.

A successful save clears the saved-match selection and resets list scrolling
after refreshing the catalog (#474). A previous row can move when the quicksave
first appears in the sorted list. Returning from the success message requires
choosing a row before Load can open a confirmation. The new quicksave is
immediately available and existing files and the active match are preserved.

The Save name editor keeps the end of the name and its caret visible (#243).
When the complete name fits the measured field width, its display is unchanged.
Otherwise a two-dot prefix marks hidden leading characters and the visible suffix
ends with the existing caret. The display window moves at Unicode character
boundaries and does not alter the stored name, input limit or output filename.
Fallback and retail compositor checks at three sizes and actual
append/backspace/save handlers verify visibility and exact save bytes.
Original caret styling and physical Mac/Retina input still need calibration.

Read-only Save, Load and Delete slot labels use the listed filename stem
(#1364). They preserve the final characters when the name exceeds the measured
row width or 48 characters. Two leading dots mark an omitted prefix. The Save
editor keeps its bounded text and uses the exact listed path for confirmation
when that text is unedited.

Both menu skins share the 24-pixel saved-match rows and use the fallback face
when a bitmap glyph canvas exceeds the 22 pixels available inside the row
(#1366). A fitting bitmap font still draws the labels. The same row geometry
determines which file a pointer selects when the list is scrolled.

The empty list uses the same label width for "No saved matches" (#1698).
When the complete notice exceeds that width, the built-in face fits the
message inside the list. Authored 64-pixel glyphs exercise front Load and
Delete and in-match Save, Load and Delete at 640x480 and 800x600.

Front Load and Delete measure the heading and shortcut hint separately
(#1700, #1701). The heading has 151 pixels inside its padding and the hint
has 610 pixels. Each keeps the installed face if it fits. A wider label
uses the built-in face only if it can show every character within the field.
Otherwise the installed face keeps the existing prefix. Authored 7, 8 and
64-column fonts exercise both fields at 640x480 and 800x600, including the
heading's last glyph before and after refresh. These checks cover OpenYR's
layout. Original dialog measurements remain open.

In-match controls reserve 19 bitmap rows above the keyboard underline,
and the footer and Save editor each reserve 24 rows for text (#1680).
The Controls summary and current track share a 28-row limit when both
are visible. Oversized glyphs use the fallback face in those fields.
The authored 32-row fixture matches fallback text at 640x480, 800x600
and 1280x800. The installed face still draws when it fits.

Save and Skirmish player-name fields support Ctrl+A and Command+A to select the
whole name (#248). Unmodified typing replaces that selection; Backspace clears
it. Releasing Ctrl or Command before A keeps the name selected in either
editor (#1319). A repeat from the shortcut cannot replace the selected name.
The Save field uses the same blue selection fill as a selected Skirmish
name. Other Control/Command text shortcuts cannot insert their shortcut letters
or erase the selection. Clipboard copy/cut/paste are not implemented here.
Ordinary Unicode text, filename filtering and existing length limits remain.
Tab, page/slot changes, mouse interaction and focus loss clear Save selection.
Focus loss also clears the tracked Command modifier.
Skirmish navigation clears name selection before moving to another field.

Handler checks cover both modifier families and both player rows, replacement,
Backspace, unsupported shortcuts, bounds and stale focus. Retail/fallback Save
composition at three sizes confines selection changes to the editor; a real
retail save retains complete match bytes and uses the replacement filename.
These are native editing choices, not original shortcut calibration or physical
Mac/Retina evidence.

Save writes through the existing atomic snapshot envelope. Named saves stay
beside the current quicksave path, with overwrite confirmation. Load requires
confirmation before discarding the current match. One worker prepares the
session and terrain while the old match remains paused. Failure leaves the
old match intact. Cancellation marks the result unwanted, so a late worker
cannot replace or resume it. Presentation is rebuilt after successful load;
queued commands and selection are discarded. The loaded slot becomes the
F5/F9 target. Restart rebuilds the same map with the same seed. Quit exits the
app; Main Menu discards the match through the explicit abort choice.
F9 opens a confirmation for its quick-load target. Escape, No and right-click
resume the active match with a fresh clock (#559). The named Load confirmation
returns to its selected row when declined.
After confirming F9, cancelling the load or dismissing its diagnostic also
resumes the active match (#561). The active match and queued orders survive
both routes.
CLI and menu loads require a regular file before reading save bytes (#571).
Explicit paths can follow links to regular files. Unix opens use nonblocking
mode in case the path changes to a FIFO, and the loader checks the opened
handle before applying the existing size bound. The error dialog leaves the
active match intact and a later Load can use the released worker.
Cancelling Restart returns to its Won, Lost or Abort dialog (#557).
A failed restart shows a diagnostic whose Back action returns to the same
dialog. Both paths preserve the outcome, active match and existing save.

A successful fresh front-menu Start chooses `quicksave.oyrsave` in the current
save folder (#306), rather than inheriting an earlier named match's basename.
The target changes only when the new prepared match commits. Returning to Main,
preview success, load failure and cancellation keep the previous target and do
not write a save. Saved-load commits still select the supplied named slot;
in-match restart retains its current target. Existing quicksave replacement,
named-save confirmation, explicit CLI startup and save schemas are unchanged.

Asset-independent native Session checks drive normal Main Menu entry, controlled
prepared-result channels and actual F5/F9 handlers. They verify protected named
bytes, exact fresh quicksave bytes, confirmation paths, three layouts and the
load/restart/preview/failure/cancel policies. They do not execute the retail asset
loader or reconstruct a saved match. `OPENYR_NEW_MATCH_SAVE_PROOF=<directory>`
exports actual synthetic compositor frames and state receipts without retail art;
physical Mac/Retina and original-game comparisons remain unverified.

A committed saved-match load from the front or pause flow briefly shows
`Match loaded (tick N): <save name>` in the existing world feedback strip (#97).
The label uses the filename stem after removing control characters and
trimming outer whitespace. It keeps up to 48 characters. When the name
exceeds that cap or the measured space after the restored tick, two dots
mark the omission and the suffix remains visible (#1678). If the strip can
only fit the heading, it shows the load and restored tick.
The notice begins after the prepared match and presentation are committed;
loading progress, failures, cancelled workers, restart and fresh setup do not
report a saved load. Explicit CLI startup still bypasses menu feedback.

That load notice has no marker and shares the existing two-second monotonic
notice lifetime and cleanup/replacement rules. It adds no modal or simulation
pause. This text and timing are native policy, not original-game calibration.
Complete restored save bytes remain unchanged. `OPENYR_LOAD_SUCCESS_PROOF`
exports matched notice/cleared compositions at three sizes from the real
retail-backed asynchronous loader regression.

Delete Game opens a separate saved-match list from Pause or the Load page.
Back, Escape and right-click return to the page that opened Delete (#569).
Returning to Load rereads the catalog and requires a fresh selection in both
skins. A deletion result dismisses to Delete before the player returns to
its caller.
Mouse selection, arrows and wheel scrolling use the same slot geometry as Load.
Delete stays unavailable until a slot is selected. Confirmation names the save,
asks whether to delete it permanently and defaults to No. Escape, right-click
and No return to the list without removing the file. Confirmation and result
pages use the current front or in-match skin; this is a native layout policy,
not an observed original deletion-dialog layout (#171, #96).

Only listed regular `.oyrsave` files in the active save folder can be deleted.
The app checks the path, extension and file type again when confirming, without
following a replacement symlink. It refreshes slots after success or failure,
clamps selection and scrolling, and shows a result with a route back. Missing
files and directory/symlink replacements produce recoverable errors. Deleting
the last slot shows the empty list with Delete disabled. The running match and
its save target stay in memory; saving again can recreate a deleted active slot.
No simulation state or save schema changes. The handler tests use temporary
files and compare complete encoded retail match bytes before and after deletion.
`OPENYR_DELETE_PROOF=<directory>` exports front/pause selection, confirmation,
success, stale-file error and empty-list frames through the shared compositor.

## Saved-file confirmation targets

Save overwrite, Load and Delete confirmations show the quoted target basename,
including `.oyrsave` (#253). They derive it from the pending intent's actual path,
not the truncated slot-list label. Long external save names keep their complete
suffix. Parent directories stay hidden; quotes, backslashes and nonprinting
characters are escaped for display without changing the actual file path.

A shared renderer measures character advances and wraps only at Unicode
character boundaries, preserving spaces. Pause text starts at `(40,72)` in its
existing body region. Front text starts at `(32,112)` below the question, within
a 568x432 region. Both skins use their own font for drawing and scrolling.
Overflow uses the wheel, Page Up/Down and Home/End; the footer reports its visible
line range. Page changes reset scrolling and resized views clamp it.

Arrows and Tab retain button navigation. Enter still requires a deliberate
press, and Delete still defaults to No. Escape, right-click and No retain their
existing return paths. Merely displaying or scrolling a confirmation neither
changes slots nor reads/writes/removes a save. Save/load/delete validation, atomic
writes, simulation and save schemas are unchanged. This is native confirmation
safety, not original-game dialog calibration or physical Mac/Retina evidence.

Fallback/retail compositor checks cover both skins at 640x480, 800x600 and
1280x800, including names with identical prefixes, long suffixes, Unicode,
repeated spaces and escaped controls. Actual-handler checks retain keyboard
choices and compare complete retail match/file bytes through overwrite decline
and accept, load decline and accept, and delete decline and accept.

Pause recovery messages (#234) now share the front menu's measured word wrapping.
The text rectangle begins at local `(40,72)`, ends 40 pixels before the sidebar,
and stops 48 pixels above the authored canvas bottom. Rows use the greater of
font line height, glyph canvas height and 20 pixels, plus four pixels of spacing.
This is native layout policy, not original-game calibration. Explicit paragraph
breaks and complete long tokens remain reachable; tokens split only at Unicode
character boundaries. The prior 50-character rows and 400-character cutoff no
longer apply to recovery diagnostics.

Up/Down, Page Up/Down, Home/End and the wheel scroll overflowing messages.
Input and drawing use the same active pause-canvas dimensions and font metrics;
resize clamps the visible offset. The footer reports the visible line range.
Both menu skins discard fractional wheel motion outside the wrapped-text
range in recovery messages and confirmations (#535).
An enabled button press in either dialog stops held-key repeats (#1376).
Back and No clicks finish normally even when a scroll or focus key was held
before mouse-down. A fresh navigation key can still interrupt the click.
Standalone Shift, Control, Alt and Super events also keep a held menu
button active (#1653). The front and pause regressions release Back and
No with the modifier still down and preserve the saved file bytes.
Keys with no dialog action, including Space and letters, leave a held
Back or No click active (#1657). The front and pause checks also cover
repeats. A fresh scroll shortcut can still interrupt the click.
Back/Escape keep the existing recovery destination and menus keep the match
paused. Named-save targets, simulation snapshots and save formats are unchanged.
`OPENYR_RECOVERY_PROOF=<directory>` exports first/last pages at three sizes from
the real-handler regression, using a controlled overflowing diagnostic after a
real save failure. Front-menu message geometry and existing pixel checks remain
unchanged. Physical Mac/Retina checks remain in #97.

Controls persist actual mute, world zoom and edge scrolling in
`~/Library/Application Support/OpenYR/interface.json`, through an exclusively
created sibling file and rename (#299). The writer tries at most 32 process/serial
candidate names using `create_new`; occupied files, directories and symlinks are
skipped without modification. It writes and syncs the owned file before closing
and renaming it, and removes only that candidate if publication fails. Existing
predictable `interface.<pid>.tmp` files are left untouched. This prevents a stale
or planted temporary symlink from redirecting the write to an unrelated file.
It does not claim safety against concurrent replacement by an actor who can
modify the containing directory.

Reads check for a regular file, check the opened handle and use a nonblocking
open on Unix (#660). The 16 KiB limit, strict fields and zoom bounds still
apply. The reader reports the path of a nonregular file and preserves the
current settings. Native EdgeScroll handler tests use owned scratch files
to verify Unix symlink-target preservation, reopening, failed publication,
Controls recovery and retry. The launcher shares this writer for its remembered JSON game-directory path
(#362; `docs/macos-app.md`). Separate helper tests cover occupied candidates,
32-collision exhaustion and owned cleanup. No retail assets or physical desktop
are needed for these filesystem checks; physical Mac delivery remains unverified.
Preference/save/load errors remain visible with a route back to the match.
Headless runs bypass preferences and retain their existing CLI behavior.

Live preference-write failures enter recovery through normal modal entry (#303).
The M shortcut therefore cancels held keys/modifiers, gestures and command modes
before showing the error, matching Pause and F5 recovery. Controls remains the
return destination. Selection, assigned teams, queued valid orders and encoded
Session bytes survive; after resuming, a fresh ground click uses ordinary Move
instead of a pre-dialog attack-move or service mode. A successful live mute
write stays nonmodal and preserves its existing input behavior.

Authored native Sessions cover attack-move/repair/sell recovery at three sizes,
protected destination bytes, stale release rejection, team recall and actual
fresh Move commands. `OPENYR_PREFERENCES_MODAL_PROOF=<directory>` exports fallback
compositor frames and state receipts. No retail art or cursor sheet is supplied;
these checks do not establish original-game or physical Mac/Retina behavior.

The retail flow test exercises the same modal handlers and compositor as the
window, including a simulated hour paused, one resumed tick, named save,
overwrite decline/accept, load decline/accept, corrupt-load recovery, cancelled
load, restart and result actions. `OPENYR_MENU_PROOF=<directory>` exports each
state outside the repository. Won/Lost menu captures set the outcome in a test
fixture; ordinary headless skirmishes still verify the actual match outcome.

The nine retail checks in `menu_flow/tests.rs` prefer `OPENYR_GAMEDIR`
(#446), matching frontend retail configuration. An explicitly absent directory
fails before setup; when unset, the standard home installation retains its
optional skip behavior. These checks cover actual retail save reconstruction,
complete Session/file bytes and modal recovery. They do not establish original
menu timing or physical Mac/Retina input.

Menu-flow test fixtures use process-local serials and exclusive directory
creation (#470). They retry occupied names up to 32 times and remove only
directories they created. The collision tests exercise preexisting and
concurrent owners and verify that retry exhaustion preserves every candidate.

## Selected Save-file identity

Choosing an existing Save slot retains its actual listed path, rather than
rebuilding a filename from the 48-character display label (#265). This also
preserves leading/trailing spaces, names disallowed for newly created slots,
and supported filesystem byte names. The unchanged selected target enables
Save and supplies the exact path for overwrite confirmation and commit intent.
Declining an overwrite preserves that target for another deliberate attempt.

An accepted character edit or Backspace clears selected identity and the slot
highlight; the editor then follows the existing bounded new-name rules. Filtered
characters, unsupported shortcuts, selection-only Ctrl/Command+A and input
ignored at the length limit retain the target. Unrelated page/list transitions
clear the selected target and its display-derived editor name, so a later Save
cannot accidentally reconstruct a shorter sibling from a stale label. Typed
new names retain their existing page-navigation behavior.

Before requesting an overwrite, the app rechecks that selected identity still
matches the current listed slot, the active save folder, the `.oyrsave` extension
and no-follow regular-file metadata. A different regular file at the same
path is still that selected path; this is not inode/content identity tracking.
Missing, unlisted, outside or directory/symlink-replaced selected targets
report recovery. Refresh the visible catalog before returning to the editor
with an empty name and selection (#1159). A failed read clears stale rows
and adds the catalog error to the diagnostic. Typed names for existing
regular files require confirmation. Yes rechecks the confirmed path's regular-file metadata without
following links before writing (#596). A missing or nonregular target opens an
error and refreshes the Save editor with no selected slot or pending name.
A regular target can be selected and confirmed again. This menu check covers
changes while the dialog is open. The existing atomic write, F5 and CLI
replacement behavior still apply. A new named save publishes only while its
destination is free (#551). If an entry already occupies that name at publication, the app reports
the error and keeps the editor name and active quicksave target. The user can
retry or enter another name. A retry against a regular file asks for
confirmation.

Asset-independent handler tests use actual temporary long, spaced and hidden
filenames plus protected siblings. They check exact confirmation/Commit intent,
decline, accepted/ignored edits, stale target recovery and byte preservation
while requesting/declining confirmations. Non-UTF-8 filename creation is checked
on Linux only. `OPENYR_SAVE_IDENTITY_PROOF=<directory>` exports fallback menu
compositions and state receipts without a Session or retail art. These do not
prove an actual retail overwrite, save reconstruction or physical Mac/Retina
input delivery; those remain separate checks.

## Saved-list keyboard navigation

Save, Load and Delete retain every regular `.oyrsave` found within the existing
scan of at most 4,096 directory entries (#308). The earlier 64-slot truncation
could hide a successfully written named save that sorted later. Entries still
sort by exact filesystem path, display names remain capped at 48 characters,
and symlinks, directories and unrelated files are excluded. The scan bound
counts all directory entries, including unrelated ones; this is not an unlimited
directory catalogue. File writing, confirmation and save formats are unchanged.

A failed menu catalog read clears cached rows, selected paths and scroll
position (#541). The front dialog returns to Single Player, where Load can
retry directly (#580). The in-match dialog returns to Pause. Entering Save,
Load or Delete through their controls reads the current directory (#549).
Files added, renamed or removed while the menu was visible appear under their
current names, and the list starts at the top without a selection. If the
directory becomes readable again, opening the list retries the read. Declining
a confirmation returns to its existing list with the selected file retained.
If a late menu movie error interrupts the front Load or Delete list, Return
restores the same list, selected save and scroll position (#1665).
If the error arrives during confirmation, Return restores the selected list
and a fresh request is required (#1667). Releasing an interrupted Confirm
press leaves the diagnostic open.
Main and Pause open even when that directory cannot be read (#578). The
Save, Load and Delete controls still report catalog errors and allow a retry
from the recovered menu.

Authored native Session tests write a real 65th named save through keyboard
dispatch, then verify Load/Delete endpoint/page navigation and exact confirmation
paths in both skins at three sizes. Save wheel/pointer selection reaches that
same file. Declining confirmations preserves every file and encoded Session.
A separate metadata fixture checks the scan bound with 4,097 regular entries
and no-follow filtering. `OPENYR_SAVE_CATALOG_PROOF=<directory>` exports fallback
compositor frames and state receipts. These checks do not reconstruct retail
saves or establish original-game or physical Mac/Retina behavior.

Load and Delete lists support Page Up/Page Down by ten slots, matching their
visible row count, and Home/End for the first/last slot (#270, #96, #97).
The selection remains visible through the same scrolling helper as Up/Down.
With no selection, the first arrow or page key selects the first visible slot
(#679). Home and End select the full list's endpoints. Empty lists remain
unselected and disabled.
Native footer hints name the page/endpoint keys. Tab still navigates action
buttons; Enter uses the selected file's exact path
through the existing confirmation flow. Save name editing is unchanged.

Clicking a Load or Delete row interrupts held navigation (#1279).
The clicked file stays selected through queued repeats, including when
the click selects the same row. Enter confirms that path, and a fresh
navigation press can select another file.

Pressing an enabled Load or Delete list button also stops held navigation
(#1299). The selection stays in place through mouse release, so Load and
Delete confirm the original path. A fresh navigation key still interrupts
the button press and moves the selection.

The endpoint/page arithmetic saturates before clamping to the slot count.
Native keyboard dispatch tests cover empty/short/long lists, focus/synthetic-key
guards, front/pause flows at three sizes and exact temporary-file confirmation
targets. Cancellation preserves all listed file bytes. Optional
`OPENYR_LIST_KEYS_PROOF=<directory>` captures fallback composer frames and state
receipts. The fixtures contain arbitrary bytes, not reconstructed retail saves;
these checks do not establish original shortcut parity or physical Mac delivery.

## Held keys at modal boundaries

Focused physical key presses are tracked separately from active world keys
(#314). Entering or leaving a menu page or Skirmish dropdown suppresses repeats
from keys already held. The same cleanup applies on focus loss, native folder
selection and prepared-load completion. A release or fresh non-repeat press
restores that key. Ordinary repeats within the same input surface remain
available for name editing, list navigation, camera movement and zoom.
Pointer invalidation that closes a Skirmish dropdown also suppresses held-key
repeats (#1374, `docs/window-input.md`).
Enter and keypad Enter activate a menu control on the initial press. Repeats
leave a held Back click active (#1317). Mouse-up returns from Controls to
Options or Pause and preserves the saved zoom.

Clearing the world-key set alone was insufficient: the next OS repeat could
insert a held letter into a new Save name, revive camera movement after Resume,
or alter a country just selected by pointer from a dropdown. The native
keyboard and pointer dispatchers now compare menu/popup context around their
handlers. Match/preview/error results also suppress held keys before presenting
their destination. Existing synthetic/unfocused key guards remain in place.

Authored Session checks cover Save editing, 24 keyboard/pointer resume cases,
country-dropdown closure, focus return without synthetic events and controlled
prepared-match commits at three layouts. Fresh presses and normal same-editor
repeats still work. Selection, pending valid orders and saved/encoded Session
bytes follow their existing transition policies. This does not reconstruct
retail saves or establish original-game timing or physical Mac/Retina delivery.

Alt/Option-modified Enter and keypad Enter do not activate menu controls (#384).
This includes overwrite, load and permanent-delete confirmations. Plain Enter,
Escape, pointer activation and Option-produced filename text retain their prior
routes. The native keyboard gate leaves the pending intent and file contents
intact and suppresses continuing repeats until release or fresh input. This is
native keyboard policy, not an original-game timing or modifier observation.
