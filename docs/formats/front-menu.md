# Native front menu

No-argument and Finder launches enter the native front menu. Explicit game,
map, save/load and headless commands keep their prior launch behavior. The
front menu holds no session until Start or a saved-match load succeeds.
The in-match flow is in [menus.md](menus.md); #110 adds the front flow for #96.

## Observed shell art

These retail filenames resolve from RA2's NEUTRAL and CACHE archives through
AssetFs. They are read from the user's install. No source or decoded art is
shipped in git.

| Asset | Canvas | Frames | Palette |
| --- | --- | --- | --- |
| SDTP.SHP | 168x199 | 2 | SHELL.PAL |
| SDWRNANM.SHP | 92x53 | 91 | SHELL2.PAL |
| SDBTNANM.SHP | 156x42 | 17 | SDBTNANM.PAL |
| SDBTNBKGD.SHP | 168x42 | 1 | SHELL2.PAL |
| SDBTM.SHP | 168x65 | 1 | SHELL.PAL |
| LWSCRNL.SHP | 632x32 | 1 | SHELL.PAL |
| MNSCRNL.SHP | 632x568 | 1 | SHELL.PAL |

The shell guide by [ArgCmdr](https://www.yrargentina.com/old/index.php?page=tutorials%2Fgui1)
helped identify filenames. Dimensions, palette selection and source pixels
were checked against the local assets. In particular, SHELL.PAL is wrong for
SDBTNANM.SHP: it turns silver edges orange. Runtime CSF labels and GAME.FNT
supply text. Malformed optional sheets fall back to plain controls.

A [Dedoimedo original-game screenshot](https://www.dedoimedo.com/games/steam-proton-ra2-yuri-revenge.html)
shows the main layout under Proton: movie at left, warning display above
right-side controls, and Exit above the version strip. It is a qualitative
layout reference; its movie phase and display scaling were not controlled.
The movie's decoded planes have a separate exact comparison in [bink.md](bink.md).

The logical shell is 800x600, centered without upscaling. Smaller framebuffers
scale it down uniformly. The sidebar starts at x=632; button art starts at
x=644. Control rows start at y=199 and advance 42 pixels. Exit/Back/Main Menu
occupy y=535. Blank row backgrounds extend through that row. The bottom cap
starts at y=577 and clips at the canvas edge. Status starts
at y=568, overlapping the movie's lower two border pixels. The same transform
handles drawing, pointer hits and saved-slot clicks. World zoom has no effect.
The status and version baselines are y=578 and y=581. A bitmap that exceeds
the remaining 22 or 19 rows uses the fallback face for that label (#1506).
The version also switches to the built-in face if the text exceeds the
144 pixels inside its padding (#1710). At 640x480 and 800x600, the authored
64-column font needs 649 pixels for "OpenYR 0.1". The 80-pixel fallback
stays centred at x=716. The 7- and 8-column fonts fit without a switch.
Dialog status messages still count rows using the body face. An authored
phase-0 check covers 19-, 22- and 32-row fonts at 800x600 and 640x480.

The observed normal control uses frame 2. Native hover/pressed phases still use
frames 3/4 pending controlled comparison. Empty rows use SDBTNBKGD alone.
The warning sheet is anchored at `(670,48)` and currently advances at 15 fps. Entry/exit transitions,
warning cadence, keyboard focus decoration and movie/shell synchronization
remain uncalibrated. The source movie advances on its declared rational clock.

## Local original renderer observations

On 2026-11-01 the installed retail game reported version 1.001. Its DDRAW
renderer exported 800x600 PNGs through the configured PrintScreen hotkey.
The Wine host window reported 1024x769, while its child menu dialog and
controls retained the 800x600 coordinates. Scaling input by the host size
missed the controls. Enumerating the game's child controls and activating the
observed Single Player and Skirmish buttons reached those pages. These were
ordinary documented Win32 UI calls; no original implementation was read or
copied. The helpers are diagnostic tools, not part of the native application.

The main capture at 08:19:45 has SHA256
`c89c6963b4abe4a5911181cf60b85285a9ae365b2a71abe8360d4e8dcc63d4a8`.
The Single Player capture at 08:24:18 has SHA256
`95f10c857a5fee120f46bfb0b43932468084f3f61a11a019c681dd40300d07f1`.
Raw images and the helper source belong to the external proof bundle for
#133. They contain retail art and are not repository fixtures.

Static header rims, blank rows, status borders and normal buttons match
RGB565 output: red and blue retain five high bits, green retains six.
The compositor applies this truncation after drawing the front shell, movie
and text. Asset decoding and world rendering retain their existing precision.
Button labels match with a two-pixel left inset relative to the art's center
and rounded-up horizontal and vertical centering. The tall header title begins
at y=9; the compact Skirmish map header uses y=3. Yellow button
text presents as `(248,252,0)`. All five enabled button images compared across
Main and Single Player match the captured original pixels exactly.

The retail regression hashes 13 RGBA rectangles with FNV-1a. Main rectangles
are `(632,0,168,8)`, `(632,140,168,59)`, `(0,570,632,8)`,
`(632,409,168,126)`, `(632,577,168,4)`, `(644,199,156,12)`,
`(644,230,156,11)`, `(644,199,156,42)`, `(644,367,156,42)` and
`(644,535,156,42)`. Single Player rectangles are `(632,325,168,210)`,
`(644,283,156,42)` and `(644,535,156,42)`. Each tuple is x, y, width, height.
No dynamic movie or warning region is included. The test also keeps the
independent palette/SHP decode checks.

The initial front page no longer paints a keyboard underline or idle help
text. Explicit native keyboard navigation retains its provisional focus cue;
pointer press and page changes hide it. A captured original Tab input did not
establish a focus change, so it does not calibrate that cue.
Scaled-down front menus use a second row for focus underlines that are one
row tall at the original size (#1163). This keeps them visible when the
compositor skips a row at compact sizes.
Standard shell button captions leave room for the compact underline at
row 35 of the 42-pixel button (#1532). The existing centering and width
apply to a fitting bitmap. A bitmap that reaches the underline uses the
fallback face whether or not the button has focus. The authored Main Menu
test exercises 29- and 32-row faces at 800x600 and 640x480.

A standard shell button also uses the fallback face when a wide bitmap
would cut off an ASCII caption that fits in full with the fallback (#1684).
The authored 32-column face clips Confirm and Keep current with the old
layout. Both captions now match the full fallback rendering at 800x600
and 640x480. The shorter Exit caption still uses the supplied bitmap.
The same underline and hit rectangles apply to both faces.

The heading correction in #142/#143 matches Main Menu, Single Player and
Skirmish Game, including the observed final glyph color. The native regression
adds three complete heading regions to the thirteen static rectangles above.
The [heading observations](front-headings.md) record the masks, source labels,
coordinates and limits. Public control measurements and original raster
comparisons now calibrate the Skirmish preview background, image bounds and
independent-axis sampling (#144, #151). The [preview observations](front-preview.md)
record exact landscape/portrait checks and numbered markers (#152). Heading
lifecycle checks cover focus and chooser return (#153). Unsupported actions
remain visibly disabled and
the version strip identifies OpenYR. Broader setup, animation timing and
physical macOS interaction remain in #96 and #97.

The original capture path used
[SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)
for PrintScreen and
[BM_CLICK](https://learn.microsoft.com/en-us/windows/win32/controls/bm-click)
on uniquely identified game controls. Queued PrintScreen window messages did
not export an image. Native helpers worked when staged inside the prefix's
C drive; Unix-path invocation failed before producing an entry marker.
No Z drive mapping or game configuration change was needed. The previously
permission-blocked macOS screenshot and recording paths were skipped.

The [animation capture observations](front-animation-oracle.md) add eleven
warning phases and fourteen visible movie phases from the original renderer.

## Match entry and recovery

Main opens Single Player, actual controls or an exit confirmation. Internet,
network, campaign and movie/credits actions are visibly disabled. Single
Player opens saved matches or the supported skirmish setup. Setup shows the
retail map's authored preview and two participants. Names, nine Allied/Soviet
countries in retail registry order, eight colors, authored start indices, opposing teams, Short Game,
three native speeds, credits and unit count feed actual setup and saved metadata.
Battle opens with two participants. Free For All opens a third slot on
maps with three distinct passable starts. When Free For All clears the team
fields, the form keeps the Battle teams for a return through the mode control
or through a map with only two usable starts (#1329). The second computer's
setup also survives periods when its slot is closed (#1332). Reopening the slot
gives it an unused color if its previous one was taken, and returns a conflicting
or unavailable start to Auto. Loading a save uses its own roster and clears
earlier form choices. Explicit starts reserve their cells, including waypoint
aliases in Battle. Country menus include Yuri after the
nine Allied and Soviet countries. Yuri uses YACNST,
YAPOWR, YAREFN, YAWEAP and YABRCK, with PCV, SMIN, four LTNKs and four INITs
in the ten-unit force. SMIN deploys into YAREFN, and that refinery packs
back into SMIN. The deployed refinery releases SLAV gatherers. The mobile
miner is not itself a dock harvester. New matches have
[mind control](rules.md#mind-control-964).
Team Alliance, difficulty and random maps remain unavailable.
Its form layout is provisional. A valid authored thumbnail takes priority.
The map title beneath that thumbnail preserves the distinguishing suffix
within its centered 136-pixel caption (#1384). Fitting titles display in
full. The authored Skirmish flow verifies both title endings and map
references at 800x600 and 640x480.
The mode and map title use separate 22-pixel rows at y=167 and y=189 (#1505).
The same fallback face fits both rows when the loaded bitmap is taller.
The compositor verifies the 22- and 32-row faces at both framebuffer sizes.
Skirmish and the Battle chooser use the shared terrain renderer when the
thumbnail is absent or invalid (#628). The chooser reports both errors when
the thumbnail and terrain fail.

Changing the selected row, closing the chooser or reloading the install
cancels an obsolete preview (#722). The next selected map starts when the
old worker leaves its slot. Returning to the same row requires a fresh
preview if the old worker was cancelled. Its late result or error cannot
enable Use Map or replace the current preview. An ongoing asset read or
decode may finish before the renderer notices cancellation.

Game Type and Game Map start at y=98 and use the fallback face when the
installed font exceeds the 28 pixels above the list borders at y=126
(#1529). The headings retain their column widths. Select Engagement keeps
the installed face. Authored 28- and 32-row fonts cover both headings at
800x600 and 640x480.

The Game Type highlight follows the current Skirmish mode while the
preview loads (#1538). When the preview is ready, it shows the mode that
Use Map will retain. A Free For All setup shows Battle for a map with
fewer than three distinct passable starts. Accepting the map applies the
existing fallback. Previewing or cancelling keeps the current roster.
The highlight reports the mode. Set the mode through Skirmish setup.

The Battle chooser measures mode labels and map titles against their list
columns (#1362). Both lists use the fallback face when the bitmap glyphs
exceed the 19-pixel row height. The 18 map rows retain their existing
selection and pointer geometry. Authored 19- and 24-pixel fonts and long
translations exercise the shared compositor at 800x600 and 640x480.
Long Battle map titles keep their distinguishing suffix in the 171-pixel
text column (#1382). The catalog retains at most 128 characters, including
two dots when it drops a prefix. The row fits the stored suffix to its font
width. Authored catalog checks cover both caps, full short labels, and
selecting the original map through its row.

If a wide font cannot fit the omission marker and any title suffix, the
chooser row and Skirmish setup caption use the built-in face (#1686). The
authored 64-column font keeps North and South visible at 800x600 and
640x480. A short title such as HQ still uses the loaded bitmap.

The Battle map list uses a 41-pixel scrollbar thumb on a 299-pixel track.
When the stock scrollbar images are unavailable, the chooser draws a dark
track, directional arrows and a contrasting thumb in the same positions
(#664). The arrows and thumb use the regular chooser pointer handlers.
Dragging the thumb to the track's top edge reveals the first map (#621).
Scrolling keeps the selected preview. See [window input](../window-input.md).
Tab and Shift+Tab move between the list and available buttons. The button
underline clears when focus returns to the list (#625). Enter there uses the
selected map once its preview is ready.
A press on Use Map or Cancel preserves the current keyboard target until
the click activates a button (#634). This lets Enter use the selected map
after an abandoned click when the list has focus.
Pressing an enabled chooser button stops held list navigation (#1299).
The ready map stays selected until release. A fresh arrow can still interrupt
the press and select another map.
Held navigation stops when focus moves between the list and buttons (#1193).
Fresh arrows work on either side. Held arrows still repeat within the list.
Clicking a map row stops held navigation (#1281). The clicked row keeps its
ready preview or finishes loading it. A fresh arrow can select another map.
Grabbing the scrollbar thumb stops held list navigation (#1277).
The drag preserves the ready preview, and a fresh arrow press can select
another map after the mouse releases the thumb.
Standalone Shift, Control, Alt and Super presses keep the scrollbar thumb
grabbed (#1655). Pointer motion still scrolls the list with the modifier
held. Mouse-up and deliberate keyboard navigation still end the drag.
The scroll arrows and track clicks also stop held navigation (#1285).
They preserve the new scroll position and the selected preview through repeats.
The footer describes Cancel when that button has keyboard focus (#1195).
Enter or Escape returns and keeps the current map.
Scrollbar clicks clear the underline and keep the Cancel hint (#1234).
The footer follows the same list or button target as Enter.
The list explains when Enter becomes available (#1218). The ready hint
appears after the worker publishes the selected preview.

The Skirmish screen uses mobile starts when the rules list a base unit
and enable bases (#935). Each side starts with one construction vehicle.
The unit slider selects its escorts. Production stays empty until the player
deploys. A second click on the selected vehicle or D creates a yard on a
clear footprint and unlocks the first power plant. See the
[opening observations](skirmish-setup.md#mobile-skirmish-openings).

Direct demonstration matches and older saves use prebuilt bases.
The Allied demo has GACNST, GAPOWR, GAREFN, GAWEAP and GAPILE. Its ten-unit
force has AMCV, CMIN, four MTNKs and four E1s. Soviet equivalents are NACNST,
NAPOWR, NAREFN, NAWEAP, NAHAND and SMCV, HARV, four HTNKs and four E2s.
Yuri equivalents are YACNST, YAPOWR, YAREFN, YAWEAP, YABRCK and PCV,
SMIN, four LTNKs and four INITs. The Yuri production
list is LTNK, TELE, CAOS, SMIN, INIT, BRUTE and YURIPR, plus structures whose
prerequisite names YACNST. `SIDEC02MD.MIX` supplies the Yuri pause plates.
It does not contain the production button sheets, so the match panel uses
the existing fallback drawing. Required/forbidden-country restrictions still
filter production, including British snipers. Setup validates required types
and body art before committing the match. Map-authored objects retain their
types and remain separate from this generated force.

Names support up to 32 characters and 96 UTF-8 bytes, with no controls or
blank-only values. Duplicate colors, starts or matching nonzero teams are
unavailable. Teams identify opposing participants in this 1v1 setup; this is
not cooperative AI. Start selection retains authored waypoint indices even
when they are sparse. Auto chooses a different point from an explicit opponent.
Changing maps clears positions absent from the accepted map. Narrow Start and
Team fields use a compact arrow when the label needs more room (#677). This
keeps Auto and the no-team value readable with fallback font metrics.
The participant headings fit their translated text within each column (#1334).
Short labels keep their existing positions. The compositor checks all five
columns at the nominal and compact sizes.
The closed participant fields use fallback glyphs when a bitmap exceeds
17 rows (#1347). This leaves room for the selector arrows and focus cue
at compact scale. The headings begin at y=34 and use the configured font
when it fits in the 25 rows above the fields. A taller bitmap uses the
fallback face before the same column-width fit (#1526).
Drop-downs support mouse and arrow/Enter selection, Escape dismissal and Tab
navigation. With a closed selector focused, Home and End choose the first and last available
value (#612). They skip missing waypoint indices and values reserved by the
other player. Both closed country fields use the same list as the dropdown.
End selects Yuri, and arrow keys step between Russia and Yuri (#735).
The dropdown and closed country field use the same localized country name
from the string table (#1336). Each falls back to its English name when the
entry is missing.
Dropdown labels use fallback glyphs when the installed bitmap is taller
than the 18 pixels available inside a row (#1345). A fitting bitmap keeps
its existing placement. The row bounds remain shared by drawing and
pointer selection.
In an open dropdown, Home and End move the highlight to the
first or last available item (#614). Enter accepts the highlighted value and
Escape dismisses it. Arrow keys keep their existing wrapping in the popup.
Clicking a disabled row keeps the popup open at its current highlight (#1177).
A left click outside dismisses the popup and consumes the click, including
over Start. Right-click also dismisses it. Middle and side mouse buttons
leave the popup and its highlight in place (#1659).
Name editing supports selection replacement, Ctrl+A and Unicode backspace;
Enter moves focus without starting a match. Invalid names disable Start.
Enter and keypad Enter stay on a focused Credits or Unit Count slider
(#1165). The arrows still adjust the slider. Tab can move focus to Start
for a deliberate keyboard launch.
When a name is too wide, its focused editor shows a two-dot marker and the
end of the name so typing and backspace remain visible (#636). Unfocused
fields and whole-name selection still display the beginning.

Selected colors come from retail [Colors] HSV values evaluated with bounded
integer ratios, avoiding float cancellation at exact component boundaries. They reach sprite remaps,
radar, fallback markers and loading bars. Short Game counts surviving
structures and mobile construction vehicles (#1000). Other units and
garrisoned infantry also count in ordinary matches. Slow, Normal, Fast and Very Fast
run at 10, 15, 30 and 60 steps per second. New matches default to Very Fast
based on the [recorded skirmish countdown](rules.md#vehicle-movement-885-to-888).
Localized Skirmish settings captions fit the measured width of their own
columns (#1486). The Speed, Credits and Unit Count labels end before their
controls. Checkbox captions stay within the form, including when Free For All
is available. Authored compositor checks cover both 800x600 and 640x480.
Skirmish settings captions, checkmarks and the speed field use the fallback
face when the bitmap exceeds 17 rows (#1503). This leaves room for the
checkmark's one-pixel inset. Numeric slider values keep their own text
height and width limits. The phase-0 compositor check uses 17- and 32-row
fonts at both framebuffer sizes.
Game Speed shows a yellow underline when keyboard focus reaches it (#1157).
The cue spans two menu pixels so it stays visible in compact layouts. Closing
the speed picker returns to the focused field. Original focus styling remains
open in #96.
The redraw clock carries fractional ticks and processes at most 250 ms of
elapsed time per redraw (#877). Excess time from a stall is discarded. Menus
and match results clear the clock, so the next live tick starts from a fresh
interval. A paused move or turn keeps its last displayed pose on resume.
The renderer finishes the remaining part of that move or turn during
the fresh interval. The next tick restores normal interpolation (#1392).
Captured WAV duration and sidebar estimates use the selected rate.
Menus schedule updates at 60 Hz. A live match uses the monitor rate up
to 240 Hz, falling back to 60 Hz for an absent rate or one below 48 Hz.
Window creation, movement, scale changes and focus recovery sample the
monitor. The camera, hull angle and unit position share the last due
deadline. Missed redraws do not shift the next deadline (#952, #1305).

In the [five-cell reversal](rules.md#vehicle-movement-885-to-888), a
Very Fast match starts travelling at step 32 and arrives at step 95 (#1594).
With uneven wakes the 60, 120 and 144 Hz tests yield 64, 128 and 155
changes in displayed position. All reach the same state after two seconds.
These are scheduled samples. Actual frame delivery depends on the host.

Only changed frames request a redraw. Panning and zooming can reuse terrain
and shroud when the map, viewport size, shading and edges match. On each
axis, use the old and new camera positions and zoom levels to find screen
pixels that sample the same map pixel. Copy matching runs and redraw
missing rows and columns. Repeated samples also carry their shroud and
faded terrain colours (#1304, #1339, #1386).

At fractional scroll positions, project a terrain edge and a sprite anchor
to the same nearest screen pixel. Round the anchor before applying the
sprite canvas offset. A fixed object then stays on its ground mark when
the camera moves in either direction (#1341).

At the left and top edges of the viewport, a sprite can remain visible
after its anchor or canvas origin moves off screen. Round half pixels
right or down on both sides of zero. This keeps a one-pixel pan from
moving a sprite two pixels. The authored shuttle and van tests compare
colour and click targets with a crop taken 64 pixels inside the view
(#1716). This is a consistency check within OpenYR.

The window title updates after the frame is submitted. Selection count,
placement, attack mode and match results update on the next redraw. During
play the tick, credit and AI group counters refresh at most every 250 ms
unless another title change is due (#1338).

[MCV Repacks](skirmish-setup.md#moving-a-yard-1020) starts checked.
Click it or use Space on the focused checkbox to change it.
Superweapons starts checked. Clearing it starts the match without the
Force Shield (#687). Crates Appear starts as `Crates=` in the map or the rules
says, or on when neither names it, and keeps the player's choice (#1860).
Build Off Ally remains disabled.
Soviet source controls differ from Allied dimensions: repair/sell are 52x32,
power pips 16x2 and tabs 32x28. Decode bounds and pointer hits use those sizes;
exact side-specific placement still needs original observation.

In the demonstration setup smaller counts take a prefix of the force.
Larger counts retain one MCV and miner, then repeat groups of four vehicles
and four infantry. Negative counts, counts larger than the map rectangle
or insufficient nearby space return a setup error.

Chrono Miner teleportation, GI deployment and country special abilities
remain unimplemented. CMIN uses the shared harvesting and unloading loop.

One loader handles preview and replacement-match jobs. It keeps the current
page's return route, shows loading, retains the old match until successful
replacement, and ignores cancelled results. Its worker prepares the session,
terrain and sprite bank before committing the replacement. Preview loading
shows the selected map and current stage. Long preview titles keep their
identifying suffix inside the 568-pixel caption (#1378). The shell shares the
bounded name fitting used by the battle loader. Two authored catalog titles
with the same prefix stay distinct at 800x600 and 640x480 and still resolve
through their original map references. The stage, cancel hint and footer
use the built-in face when a wide bitmap cannot show the complete message
(#1688). The Battle chooser uses the same width check for the pending
preview caption below its list. Authored 64-column and 8-column fonts
verify the fallback and the fitting bitmap at both shell sizes.
Match loading uses the retail
selected country screen, the selected map thumbnail and preparation bars;
see [loading-screen.md](loading-screen.md) for asset evidence and calibration
limits. The bars represent completed stages, not elapsed time or network peers.
The front preview button uses the same Cancel label as the Battle chooser.
Its hint names Escape and Enter (#1690). Clicking Cancel, pressing Escape,
or using Enter or keypad Enter returns to Single Player. The worker checks
for cancellation before each stage. An immediate retry captures its
map and setup and waits for that worker to stop. Cancelling again removes the
queued retry. Stale progress and results cannot replace the active screen.
Starting a match drops the movie, preview and front art, clears Shift/Control
and suppresses keys held through the transition (#115, #490). Return-to-menu drops
the match, queued input and old
presentation. Abort requires an explicit discard choice. Won/Lost screens
also offer Main Menu. Front loading failures keep the front context and a
usable route back. If the initial Skirmish preview fails and the Battle
catalog has maps, Return opens the chooser (#606). Accepting a ready preview
commits the selected map. Back returns to Single Player if no Skirmish preview
has been accepted. An empty catalog or a deliberate preview cancellation
retains the Single Player route. An authored test exercises the actual workers
with a missing map and a small alternate map, then captures the diagnostic,
chooser and accepted setup with `OPENYR_FRONT_PROOF`.
If a chooser preview fails, Enter or keypad Enter with the list focused
retries the same row (#1185). The footer shows the shortcut. A held repeat
leaves the active map alone when the preview becomes ready. A fresh press
accepts it.
Navigation that stays on the same row keeps the diagnostic (#1201).
Clicking the failed row or pressing Enter can retry it.
When the thumbnail and terrain fallback both fail, the chooser wraps the
diagnostic within the body below the list (#1247). The text uses measured
glyph widths and fits as many lines as the body allows before the footer.
The authored unknown-theater and invalid-thumbnail case shows both reasons.
If the installed font would clip the diagnostic, the chooser uses the
fallback face when it can display the complete message. Shorter errors
that fit keep the installed face (#1528).
Front reload clears the previous installation's catalog, art, and previews
before opening the selected directory (#640). If opening fails, the menu uses
fallback visuals and a failed Skirmish preview returns to Single Player. Once
the directory opens, its current catalog and art load before the movie. An
authored directory test takes the install offline, restores it with a different
map, and verifies that the restored map's preview can be accepted.

A movie failure can be dismissed while the other controls remain usable.
Front startup keeps the preferences and presentation diagnostics together (#1197).
A later movie decode error also appears in the existing Main Menu recovery
dialog. If it interrupts Single Player, Return resumes that page and the
player makes a fresh Load or Skirmish selection (#1672).
If the player is already in Skirmish setup, dismissing the diagnostic returns
there with the edited settings and prepared preview (#1661).
If the player was choosing a Battle map, Return keeps the selected row,
scroll position and ready preview (#1663). Use Map still requires a fresh action.
A late movie failure preserves the saved-match diagnostic and return route (#1199).
The combined dialog returns to the selected saved match at its previous scroll
position.
A movie error added to an open diagnostic preserves Return input (#1289).
The keyboard underline and held click stay active. Enter or release on Return
dismisses the combined message to its original destination.

The first Tab on Main Menu selects Single Player, and the first Shift+Tab
selects Exit. Further navigation skips disabled actions. Single Player uses
the same first-focus rule. These are native keyboard navigation choices.

Front-flow tests accept `OPENYR_GAMEDIR` for a supplied retail install (#484).
An explicit path must be a directory. With the variable unset, the tests skip
if the standard macOS folder is absent. Recovery checks require successful
retail front-menu startup before replacing the page with test diagnostics.
Set `OPENYR_FRONT_PROOF` to an external
directory to capture the menu, preview, loading stages and resulting match.
The cancel/retry regression drives the shared mouse and keyboard handlers,
checks the requested credits after start, and verifies that the sprite bank
is ready when loading ends. Synthetic worker tests hold completion so queued
cancellation, captured setup, stale progress and recovery routes are checked
without timing assumptions. Physical window input and live audio output are
not covered by these compositor captures.

Native startup and
load center the world viewport using its actual zoom, excluding the sidebar
(#114).

Player-name fields accept Ctrl+A or Command+A selection and ignore unsupported
modified text shortcuts (#248), consistently with the Save name editor.
Typing replaces the selected name and Backspace clears it; field navigation and
focus loss clear selection. Command is tracked separately from Control, so world
command/control-group routing is unchanged. See [name editing](menus.md).

## Options and Keyboard

The local original renderer exported Options and Keyboard at 800x600.
Their capture SHA256 values are
`a0c209f5a576b851c1e2c8ceebebaa8b58876af924d81145e25b4575010d87a1`
and `50f9c319954600966164e666857dbadcb099f3bb8bab11c6e2127775137733ee`.
The native pages use MNSCRNL.SHP and the existing shell, GAME.FNT and CSF
strings. The lit checkbox matches LOCALMD.MIX PCX entry `04de6c4b`. The unlit
box uses `429d62c3`. The three volume tracks begin at x=123, 269 and 416 on
y=470. The scroll control starts at (357,330). Fifteen original crop hashes
cover both headings, the backdrop, labels, buttons, the lit Tooltips control
and the three complete volume controls at original values 0, 7 and 7.

Tooltips, Target Lines and See Hidden Objects fit their captions into
the column from x=166 to x=336 (#1544). A bitmap taller than 16 rows
uses the fallback face for those captions and the text checkmark. The
last two rows remain available for the compact keyboard underline.
Authored frames check a long Tooltips caption and both font heights
at 800x600 and 640x480.

The Scroll Rate caption fits the space before the right-aligned speed
value, with at least four pixels between their text bounds (#1534).
The pair uses the fallback face if the installed bitmap exceeds the
22 rows above the top bevel or the speed value leaves no caption space.
Fitting text keeps its position. The authored Options frames check a long
translation and 22- and 32-row fonts at 800x600 and 640x480.

The three localized volume captions fit the 129-pixel span above each track
and value well before centering (#1488). Authored long captions match fitting
references at 800x600 and 640x480. The captions begin at y=445 and have
23 rows before the top bevel at y=468. A taller bitmap uses the fallback
face for the caption, while slider values use their own limits (#1512).
Music, sound effects and voices have independent levels from 0 to 10.
Existing installations start at 10 on each control to preserve their mix.
After clicking an Options slider, Tab and Shift+Tab continue from that slider
(#1155). The keyboard cue appears on the next focused control. The first Tab
on a fresh Options page still selects Keyboard, or Back with Shift. Authored
input checks cover three framebuffer sizes and the compositor cue at 800x600.
The Options footer shows the keyboard-focused control's hint when the
pointer is off the controls (#1181). Hovering over another enabled control
shows that control's hint.
Left, Right, Home and End adjust a focused slider. With Alt/Option,
Command/Super or Control held, those keys are suppressed until key-up or a
fresh deliberate press, so releasing the modifier cannot change or save the
setting through key repeat (#1173).
A later modifier also stops an already-held key (#1187), even when pressed
and released between two repeats.
Moving focus stops a held adjustment (#1189). Tab and mouse focus changes
require a fresh adjustment press on the next Options control.
Grabbing the same slider also stops repeats from the prior adjustment (#1273).
The thumb follows the pointer, and a fresh arrow press can adjust it again.
An active slider drag continues through rejected modifier chords (#1295).
Standalone Alt, Super, Control and Shift key presses also keep a held
Options thumb active (#1352).
Mouse motion still adjusts and saves the setting after the rejected key.
Enter and keypad Enter keep focus on the slider and leave its value and click
cue unchanged (#1179). These keys also leave a held thumb active, so the
player can keep dragging and saving the value (#1297). Space and its repeats
also leave the held Options thumb active without changing its value (#1522).
Arrow adjustments still change the setting.
The scroll rate applies to edge and keyboard panning. Tooltips controls
the battlefield sidebar. Keyboard can assign Attack Move to an available
letter and restore A. The native preferences file stores these choices.
A captured key's repeats stay out of menu navigation until release (#1269).
The current control retains focus when the Reserved diagnostic appears. A fresh
arrow still navigates.
After saving an assignment, focus returns to the new-hotkey field (#1271).
A fresh Enter starts another capture.
The capture stays active if the pointer leaves the framebuffer or a resize
clears pointer tracking. Window focus loss and Escape cancel it (#1311).
Right-click also dismisses the active prompt and keeps the Keyboard page and
its focus. A later right-click returns to Options (#1518).
If the front movie fails on Options, Keyboard or Controls, Return restores
the page and preserves its applied settings (#1669). A fresh New Hotkey
action is needed to restart an interrupted capture.
Clicking the new-hotkey field gives it keyboard activation. After dismissal,
Enter reopens capture there and preserves the saved binding (#1520).
The new-hotkey prompt starts at y=400 and reserves the compact focus
underline starting at y=420 (#1536). Text uses the fallback face if the
bitmap exceeds 20 rows. The idle hint, capture prompt and proposed key
keep their position and fit above the cue at 800x600 and 640x480.
Standalone modifier presses leave the capture prompt active (#1356).
Repeats from a rejected chord stay out of menu navigation after a plain
key reaches Assign. A deliberate assignment still saves the binding.
Activating Reset All with the keyboard keeps its underline and focus
(#1313). The reset saves the default binding and clears the pending key.
Assign and Reset All reserve the last two button rows for the compact focus
underline. Their captions start three rows below the top and use the fallback
face if the bitmap exceeds the remaining 20 rows (#1514). Translated action
captions fit the 122 pixels inside each button's bevel before centering
(#1524). Authored frames cover the fallback and bitmap faces at 800x600 and
640x480.
The display, campaign difficulty, target lines, hidden objects and network
controls remain unavailable. OpenYR controls opens mute, zoom, edge
scrolling and game data selection.

Game Data Folder
opens the existing macOS picker, restores the system pointer for the dialog,
validates both root MIX archives before remembering the directory, then reloads
front art, pause-menu art and audio. The pause-menu font, labels and backgrounds
are replaced from the selected install as well (#118). Invalid/cancelled
selections retain a recovery route.
The chooser's script and acceptance helper are tested separately; physical
desktop/Retina/resizing exercise remains open in #97 because the live binding
was unavailable.

Front artwork, the Battle catalog, and menu music use the same mounted asset
catalog (#852). A readable catalog can still supply the intro when the movie
is missing. A worker builds the sound bank and decodes the intro after the
front menu mounts the assets (#867). The window starts playback with the
current mute and volume settings when it receives the result. A directory
change discards the old result and retains only the latest pending request.
An accepted match clears that request and discards any old menu audio.

The music router selects THEMEMD.INI's INTRO sound, even though Normal=no
excludes it from the match playlist. The existing CoreAudio worker owns its
playback and mute state. This is separate from the silent Bink movie.

The retail flow test drives actual handlers and composition through initial
menu, disabled modes, single player, preview, start, save, abort/return, options,
front load, result/return, cancellation, load error, movie error and exit
confirmation. A separate test compares every used shell sheet pixel and rendered
button bevels to the scoped palette decode. Proof remains outside git.


## Saved map selection

Native front and pause loads follow the installed map reference in new match
saves (#159). A save created on Alamo can be loaded from the default EB1 front
menu. The asynchronous job rebuilds that map's session and terrain before
replacing the map name, sprites and audio state. Failed or cancelled jobs retain
the prior map and match. Version-1 files still use the current map because their
envelope has no filename; explicit CLI loads retain their supplied-map check.
The actual-handler regression checks front loading, pause loading across maps,
cancellation, malformed files, absent map assets and mismatched setup hashes.
The broader original chooser and setup layout remain in #96.

## Saved-file confirmations

Load/Delete confirmation pages show the pending target's full quoted basename,
including the extension, with measured wrapping and scrollable overflow (#253).
They share filename escaping and layout with the pause flow while retaining
the front font and 800x600 shell transform. Arrows/Tab still select the buttons;
Page Up/Down, Home/End and wheel input scroll the name. Delete defaults to No,
and cancellation retains its selection and file. See [confirmation policy](menus.md).

## Recovery message layout

Front recovery messages use a 568-pixel text width at `(32,72)` inside the
632-pixel body (#161). Lines use the loaded GAME.FNT glyph widths and tracking,
or the eight-pixel fallback advance. Newlines, blank paragraphs and CRLF input
retain their line breaks. Wrapping prefers whitespace; an unbroken filename
or token splits at a Unicode character boundary. Layout borrows the original
string and never truncates the diagnostic to a character limit.

The text viewport ends at y=544. Line spacing is at least 24 pixels and grows
to cover taller optional fonts. Overflow scrolls with Up/Down, Page Up/Down,
Home/End or the wheel. The footer shows the visible line range. Opening another
page or message resets its scroll position. A diagnostic with an appended movie
error retains its current first visible line (#1267). End can reach the added
error. Back, Enter on Back and Escape retain their recovery routes.
Scrolling stays within the recovery dialog.

`retail_recovery_messages_use_font_width_and_stay_inside_the_panel` checks
proportional widths, Unicode token reconstruction, all reachable lines,
composition bounds and scaled Back hit boxes. The actual-handler test
`retail_front_recovery_messages_wrap_scroll_and_return_through_actual_handlers`
exercises short, multiline, overflowing and unbroken diagnostics. Set
`OPENYR_FRONT_PROOF=<external-dir>` while running that test to export shared
native compositor frames at presentation phase 0, including both ends of
overflowing messages. These frames contain retail art and stay outside git.
This is a native recovery policy; original dialog geometry and behavior remain
under #96. In-match message layout is unchanged by this slice.

## Native click feedback (#344)

An enabled button uses SDBTNANM frame 2 at rest, 3 on hover and 4 while
held under the pointer. Dragging out of a held button restores the idle art
(#1169). Re-entering its hit box restores the pressed frame. A persistent
action flashes frames 4 and 3 on release. The other
frames show mechanical parts. Frames 5 through 10 withdraw the switch
tray and frames 16 through 11 close the metal cover. Changing pages now
retracts, reveals or replaces the affected sidebar rows. Unchanged rows
stay visible. Navigation takes effect immediately, including during motion.
Hovering an enabled incoming button shows its normal hover frame and
caption during the drawer animation (#1540). Moving away lets that
row show its current animation frame again. Disabled and outgoing rows
keep their transitions. Authored frames check phases 0, 6 and 11 at
800x600 and 640x480.
When hover, press or keyboard focus reveals an incoming button, its
transparent pixels show the shell backing (#1542). The authored
comparison matches the steady button row at 800x600 and 640x480.
The twelve presentation steps use the existing 15 Hz shell clock. Original
wall-clock transition timing remains open in #96.

An accepted left-click or Enter press plays the event named by
`[AudioVisual] GUIMainButtonSound` in the active rules. Retail RULESMD.INI
selects `MenuClick`, and SOUNDMD.INI assigns it `umenucl1` at 60 percent
volume. A rules file that omits the key gets the same click. An empty value,
an unknown event or a missing sample leaves the button silent. Muting the
menu suppresses the cue. The public
[CnCNet sound definitions](https://github.com/CnCNet/cncnet-yr-client-package/blob/7c07586445947825846a9cd39cceb396474755ef/game-assets/cncnet.pack/soundmd.ini)
also list the retail click sample and volume.

Authored tests check frame progression/caps/expiry, missing/short optional
sheets, navigation semantics, accepted mouse/keyboard cues, disabled/cancelled/
repeated/muted input and exact Session-byte preservation. The PCM fixture is an
authored tone, not a retail menu sound; its decoded mixed output is nonzero.
`OPENYR_MENU_CLICK_PROOF` with `cargo test -p yr-app menu_click -- --nocapture`
exports native-compositor phase PNGs, the synthetic WAV and cue log. These
checks do not establish retail click artwork/audio, live audio-device playback,
physical Mac/Retina delivery or original transition parity under #96/#174.

## Configured retail frontend verification (#441)

The eleven retail tests in `frontend/tests.rs` accept `OPENYR_GAMEDIR` before
trying the usual home installation path. An explicit path that is not a
directory fails with that path in the assertion message. An existing explicit
directory is opened through AssetFs; invalid archives or missing required art
fail the existing assertions. Without an override, an absent home installation
still skips, allowing asset-free CI.

The warning and recovery compositor tests share the same lookup (#476).
The warning test checks 26 saved phase fingerprints and repeats phase 89
in two later laps. The recovery test checks measured retail glyph widths,
scrolling, composition bounds and Back hit boxes. The phase comparisons
retain the static evidence for #174. Playback clock calibration remains open.

```sh
OPENYR_GAMEDIR=/path/to/RA2 cargo test -p yr-app --lib frontend::tests::retail --locked -- --nocapture
```

The cohort covers chooser/setup backgrounds, captured headings and static
regions, shell button source pixels, marker artwork, complete Skirmish preview
regions, available catalog previews and setup sliders. It passed against the
Linux retail installation. These existing hashes retain their original masks
and exclusions, including #164's one-pixel chooser marker gap; they do not
establish full-window parity or elapsed-time, physical input or macOS behavior.
The optional `OPENYR_BACKDROP_PROOF`, `OPENYR_TITLE_PROOF`,
`OPENYR_PREVIEW_PROOF`, `OPENYR_FRONT_CALIBRATION_PROOF`, `OPENYR_MARKER_PROOF`,
`OPENYR_CHOOSER_PROOF` and `OPENYR_SETUP_PROOF` directories export composed
comparison frames outside the source tree.

## Screen after a match (#1923)

A match that kept [counts](rules.md#match-score-1923) ends on a score screen
in the shell of the front menu. An older match ends on the card described in
[menus.md](menus.md#match-flow).

### Art, words and music

The [Ares documentation](https://ares-docs.readthedocs.io/zh-cn/latest/new/sidescountries/scorescreens.html)
names the files. Each was found in the installed archives.

| Part | File |
| --- | --- |
| Picture, 632x568 | `MPASCRNL.SHP`, `MPSSCRNL.SHP`, `MPYSCRNL.SHP` with `MPASCRN.PAL`, `MPSSCRN.PAL`, `MPYSCRN.PAL` |
| Ten bars, 440x36 | `MPASCRNLBAR01.PCX` to `10`, and the same for `S` and `Y` |
| Flags, 47x23 | the PCX files of the loading screen |
| Music | `[SCORE]` in `THEMEMD.INI`, for a victory and a defeat |

The page says that two bars hold captions and up to eight hold players. Side
letters follow the player's country.

No public source gives the place of the bars. Each bar is a tinted copy of the
picture behind it, so matching the edges of both finds where it was cut. The
Allied and Yuri bars fit best at x=96 and y=116, with a step of 36. The Soviet
bars fit one row higher. OpenYR draws all three at y=116.

The words come from the installed string table. `GUI:SkirmishScore` is the
title. `GUI:Player`, `GUI:Kills`, `GUI:Losses`, `GUI:Built` and `GUI:Score`
name the columns, which are also the only ones with a description
(`STT:MPScoreLabel...`). The table also has `GUI:Economy`, a column of the
Tiberian Sun screen, but no description for it, so OpenYR leaves it out. `TXT_TIME_FORMAT_HOURS` and
`TXT_TIME_FORMAT_NO_HOURS` format the length. `GUI:Continue` and
`STT:MPScoreButtonContinue` belong to the button.

The kills description speaks of units, and the built one of buildings and
units. OpenYR counts both in every column.

The length is the number of ticks at the speed of the match, so pauses do not
count.

[Repeat](https://modenc.renegadeprojects.com/Repeat) makes a theme start over.
The installed theme sets it. Without it the music ends after one pass.

### Input

Continue has the focus, so Enter returns to the main menu, as does a click.
Restart plays the same match again, and cancelling or a failed load returns to
the score. Quit leaves OpenYR. Escape and a right click do nothing, as on the
older card, because a key pressed in the last second of a match must not throw
the screen away. Saved matches load from the main menu. A save made with a
recorded outcome opens the score again.

### Choices

- No public picture of the screen with readable positions was found. The
  columns, the flags, the player's colour for a whole row and the order of the
  captions are OpenYR's own arrangement inside the measured bars.
- The first bar shows the result. The string table has a label for a game
  number there, which a local match does not have.
- Bars without a player are not drawn.
- Restart and Quit are additions. Continue is the only button that the string
  table describes for this screen.
- The status line splits the counts of one row into units and buildings and
  adds money. It follows the pointer. Left, Right or a click choose the row,
  and a line in the player's colour marks it.
- Missing art leaves the ordinary shell with darkened bars.

Nothing here has been compared with a running copy of the original game.

`OPENYR_SCORE_PROOF=<file>` makes the test `painted_screen` write a picture
with art painted by the test. `OPENYR_SCORE_PRIVATE=<directory>` makes the
installed-art test write the three real screens, which must stay private.
