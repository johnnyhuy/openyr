# Match loading screen

The supported two-participant skirmish uses the retail multiplayer country artwork,
with the selected match's map thumbnail in its lower-right preview frame.
This is separate from the shell panel used while preparing Skirmish setup.
The shared compositor handles both front-menu starts and pause-menu restores.

## Retail assets

All country pairs resolve through `RA2MD.MIX/LOADMD.MIX` in the supplied install.
These names are confirmed against the MIX CRC IDs and are included in the
inspection tool's name database.

| File | MIX ID | Bytes | Observed contents |
| --- | --- | --- | --- |
| `LS800USTATES.SHP` | `6affc0dc` | 481232 | 800x600, one full-canvas frame, compression 2 |
| `MPLSU.PAL` | `7a0171a5` | 768 | 256 six-bit RGB triples for the American loading artwork |

The other selectable countries use these verified SHP/palette pairs from the
same archive. Every SHP is one 800x600 compression-2 frame, 481232 bytes; every
palette is 768 bytes. No guessed fallback palette substitutes for a country.

| Country | SHP | Palette |
| --- | --- | --- |
| Korea | LS800KOREA.SHP | MPLSK.PAL |
| France | LS800FRANCE.SHP | MPLSF.PAL |
| Germany | LS800GERMANY.SHP | MPLSG.PAL |
| Britain | LS800UKINGDOM.SHP | MPLSUK.PAL |
| Russia | LS800RUSSIA.SHP | MPLSR.PAL |
| Cuba | LS800CUBA.SHP | MPLSC.PAL |
| Libya | LS800LIBYA.SHP | MPLSL.PAL |
| Iraq | LS800IRAQ.SHP | MPLSI.PAL |
| Yuri | LS800YURI.SHP | MPYLS.PAL |

The loading-art cache is bounded to these ten known pairs. Yuri's badge is
`YRII.PCX`. `[Colors]` has no Yuri load entry. The caption uses the red from
the existing Yuri reference composition, `[255, 20, 20]`, which quantizes to
`[248, 20, 16]`. Country title and
brief labels use the selected country's CSF keys. Badges are 47x23 PCX files
with their own palettes and transparent magenta, scoped to the selected country. Caption colors use retail
[Colors] AlliedLoad=164,255,255 or SovietLoad=0,235,255, interpreted through the
same HSV conversion as house colors. Player labels and bars use the selected
names and color indices. Validated saved metadata selects these before
session reconstruction rather than showing the previous match's country.

The SHP has a 32-byte combined header and frame record. Its 600 rows each
contain a two-byte length of 802 followed by 800 indices. Index zero is drawn
over black. Palette expansion uses the existing six-bit conversion, then
the shared RGB565 presentation quantum. The campaign palette `LS800A01.PAL`
and generic `MPLS.PAL` are not substitutes for this country image.

Source SHA256 receipts:

```text
LS800USTATES.SHP d1f01f393ae5abc1840093899c2353e3aca4b221678c213004adc7d0a6eb5b6c
MPLSU.PAL a9e530e442a886cc8a82c978b0a97a58991508a16e9ecb979f25bb55e6cd9d47
```

The original untouched country-map receipt was `(450,32,316,313)`, 98908
pixels, RGBA FNV-1a `97061e52e7661e85` after RGB565 quantization. The country
name now occupies its observed lower-right position inside that panel. The
current source-art regression checks `(450,32,316,268)`, 84688 untouched pixels,
with independent raw-row/palette hash `12a2489dceca70f1` for America, at every
stage. All ten countries also compare every pixel in that untouched region
against their own raw rows. This checks source composition separately from
the original text measurements below.

## Map and loading state

The match preview is fitted into `(500,380,216,166)`, inside the stock lower
frame. It keeps both axes and uses black letterboxing. Valid narrow thumbnails
get at least one framebuffer sample on the short axis (#1516), with the
same sample positions for ordinary thumbnails. The existing preview
loader prefers the map's authored image and otherwise renders its terrain.
If the authored thumbnail is absent or invalid, the preview loader tries the
terrain renderer (#628). A failed preview leaves the pane black and does not
prevent a valid match from loading. Missing country art uses a dark background
with the map and controls still visible. The specialty title uses light text
on that background and keeps its measured black text when the selected
country's image is present (#645). Country decoding requires exactly one
800x600 frame.

Fresh starts keep the accepted Skirmish preview while the worker builds
the match background (#731). This avoids reopening the map for a second
thumbnail or rendering a second static preview from terrain. Restart and
saved-match loads keep the pane black until the active worker sends a preview,
even when the loaded map has the same name as the last Skirmish map (#765).
Restart and saved-match workers use the same parsed map and asset catalog
for the loading preview and battlefield raster (#827). Fresh starts,
restarts and saved loads carry those inputs forward from session setup
(#829). Authored checks rename the source map when Terrain begins and
compare preview and battlefield pixels, live artwork and complete save bytes
with uninterrupted loads.
For windowed menu loads, the worker also prepares the sound bank and first
two playable music tracks after Artwork (#849). Audio keeps the map's parsed
INI overrides even if the map disappears after session setup. It opens its
base asset namespace with cancellation checks and checks again between
music candidates, between AUD chunks (#917), and during WAV and bank
decoding (#919). Sound, EVA and theme INIs also check Cancel during
parsing, and typed sound registration checks between batches (#921).
Loose and archived sound-bank indexes check Cancel every 64 entries (#925).
Sidebar and audio preparation check Cancel during CSF parsing (#927).
The player catalog uses that string table and loads cameo art. Computer
catalogs prepare only production data, and setup checks Cancel across
candidate batches including rejected entries (#930).
Cancel discards unfinished audio preparation and ends the load.
The window starts playback after accepting the worker's result, using
the current mute and volume settings. An audio error still allows the
match to start silently. Headless loading skips this preparation.
The Artwork stage prepares the battlefield shroud and fog sheets from the
already mounted base catalog (#1501). It checks Cancel between frames and
hands the decoded pair to the window. Missing or malformed sheets keep the
hard-edge fallback. The window accepts the prepared masks without reopening
the install. An authored Start check moves the source files between worker
completion and acceptance and compares both masks, the first frame and the
match snapshot.
The worker can report the resolved map before its preview is ready. The app
discards cancelled progress and images. A queued retry captures its own setup. The old active map changes only when loading succeeds.
A queued battle retry displays "Finishing the cancelled load..." until the
previous worker stops (#630). The replacement worker restores the localized
Loading label in the same position. A held Cancel click or keyboard underline
continues through the worker handoff (#1283). Releasing on Cancel or pressing
Enter returns to the same page as cancelling while waiting.
A result that arrives during a held Cancel click waits for the click to resolve
(#1321). Release on Cancel returns to the previous page without replacing the
match. Release outside the button or loss of focus lets the result proceed.
Standalone Alt, Super, Control and Shift key presses keep the Cancel click
active while a result is ready (#1354). The modifier-state update and release
still run. Front and pause input checks verify that mouse-up on Cancel keeps
the previous page and any active match.
Keys with no loading action also leave the held click active (#1358).
The same checks cover Space, a letter and Home. Tab and arrow navigation
still move keyboard focus, and Enter or Escape can cancel directly.
Pressing Cancel also suppresses repeats from navigation keys that were
already held (#1380). The ready result waits for mouse-up in front and pause
loading. Fresh navigation can still move focus to the keyboard.
Generated previews and match backgrounds
check Cancel while loading tile templates, painting the raster and resampling
it (#718). Fresh starts, restarts and saved-match reconstruction also
check Cancel between tile and overlay batches while building the simulation
terrain (#756). Initial placement planning checks Cancel between batches of
placed map records, before each base and starting unit, and before the first
simulation step (#901). A cancelled load discards the unfinished session.
The battlefield renderer and live sprite bank also check
Cancel between infantry sequence and map-unit art checks (#758). The sprite
bank checks it between structures. The worker drops partial output and
releases the slot for the next request. Saved-match reads check Cancel before
opening the file and between 64 KiB chunks (#762). The saved simulation
decoder checks cancellation again between 64 KiB of JSON input (#769).
The match worker hands the parsed map and mounted asset catalog to the live
sprite bank (#823). The battlefield renderer and sprite bank use the same
object records when deciding which sprites to draw.
The preview, saved-map lookup, session, battlefield and sprite bank check
Cancel while opening loose files from the data directory (#789) and while
mounting and indexing the base archives (#791).
The same paths also check Cancel while scanning installed add-ons and
parsing their INI patches (#802). A retry keeps the existing pack order.
Preview start validation, match setup, the battlefield raster and the
sprite bank also check Cancel during theater mounts (#800). Cancel drops
the partial switch and releases the worker for a retry.
The preview, session, battlefield and sprite bank also check Cancel while
reading an external map
in 64 KiB chunks (#767). Both readers discard partial data on cancellation.
Those same paths now check Cancel between compressed terrain chunks
(#777) and between blocks of map INI lines and pack base64, including
authored thumbnails (#779). Rules, art and theater tileset parses on
those paths stop after every 64 lines (#783). No partial map, rules
file or thumbnail is published.
Preview preparation also checks Cancel while finding generated start tiles
and converting authored RGB thumbnails to RGBA (#816).
Placed terrain and object records check Cancel during typed conversion
after the INI is read (#805). A cancelled parse returns no partial map.
Session construction, battlefield rendering and sprite preparation also
check during typed rules conversion (#785). A cancelled conversion discards
the registries built so far.
Map overrides and add-on patches check Cancel while merging their INIs
(#818). A cancelled merge discards the partial rules. Match setup uses
the same merged INI for participant and radar colors.
Terrain setup and map rendering also check Cancel while expanding the
theater tile index (#787). Partially generated filenames are discarded.
Radar setup checks the same signal during its tileset INI parse, filename
expansion and terrain painting (#898). Cancel discards the partial minimap
and stops session setup. Optional radar data errors still allow the match
to start with an empty minimap.
Match setup checks Cancel before and after decoding cursor art and between
batches of 16 frames (#913). Cancelling drops the partial cursor cache and
stops session setup.
Sidebar art preparation checks Cancel between sheets and after each
batch of four SHP frames (#915). Match setup discards the unfinished
sidebar on cancellation.
The current compressed chunk or 64-line INI block can finish before the
next check.
Missing art uses the ordinary marker fallback. Mapped assets, individual
decodes and other setup steps may finish their current operation before
checking Cancel.
Restart captures its Won, Lost or Abort dialog as the return page (#557).
Cancel returns there immediately, and a failed restart returns there after
the player dismisses its diagnostic.
An accepted F9 quick-load resumes the active match on Cancel (#561). A load
failure keeps that match paused until the player dismisses the diagnostic.
The resumed clock drops time spent loading or reading the error.
A named Load confirmed from the saved-match list returns to that list on
cancellation or after dismissing a failure (#574). The selected path and
scroll position remain available for retry in either skin. The in-match
clock stays paused while the list is visible.
If the front-menu movie fails while the named-load diagnostic is visible,
its error joins the existing message. Dismissing the dialog still returns
to the selected row (#1199).

One local progress row represents this process preparing the match for both
participants. A computer opponent does not have an independent loading client.
Completed stages advance the bar without a measured percentage, remote status
or artificial delay. The row uses the selected human name, color and badge.
The player name keeps both brackets and its identifying suffix when the full
label exceeds the field (#1327). Names that fit are drawn in full.
The lower-right map or checkpoint caption keeps the end of a long name
and uses two leading dots to mark omitted text (#1323). Names that fit
are drawn in full. The shared compositor checks that two checkpoint names
with the same long prefix stay distinguishable at 800x600 and 640x480.
An empty loading art cache uses neutral gray for the name, bar border and
stage fill, matching the missing-rules player palette (#647). Loaded colors
still come from the rules.
`GAME.FNT`, the selected specialty `Name:` key and full `LoadBrief:` value,
`GUI:LoadingEx` and the selected country's `Name:` key supply the retail text.
The specialty keys are `para`, `beagle`, `gtgcan`, `tnkd`, `snipe`, `dtruck`,
`deso`, `terror` and `ttnk` in retail country order. The Libyan briefing key
is actually spelled `LoadBrief:Lybia` in the supplied CSF. These are presentation
labels; country choices do not implement absent special gameplay abilities.

## Public original loading observation

[CodeWeavers' compatibility page](https://www.codeweavers.com/compatibility/crossover/command-and-conquer-red-alert-2-yuris-revenge)
provides a direct 800x600 original loading PNG, captioned as a CrossOver 13.1.0
capture on macOS 10.9. It shows the Yuri loading layout in a static frame. The
[original image](https://media.codeweavers.com/pub/crossover/website/appdb/255644f70a7152708e96c9dd87e773e2.png)
has SHA256 `c803596685de291f2d50aa36ad3762140c3a49fbdb30b43a4dc2de5f3e8da768`.
No original implementation code or process memory was read. Public country
asset/key documentation helped locate candidates; every used file/key is
verified in the supplied archives and CSF.

| Element | Observed native-canvas position | Verification |
| --- | --- | --- |
| Specialty title | `(20,90)` | uppercase, black; 119 foreground pixels |
| Full briefing | `(20,158)` | 400-pixel word wrap, 17-pixel line pitch; 2854 foreground pixels |
| Loading label | `(20,300)` | 201 foreground pixels |
| Country label | right aligned to x=740, y=310 | 89 foreground pixels |
| Country badge | `(117,323)`, 47x23 | 716 non-magenta source pixels |
| Human name | `(174,326)` | bracketed; 306 foreground pixels |
| Progress border | `(21,329)`, 86x11 | observed geometry; native stage fill/style |

The briefing wraps at character boundaries when a localized word exceeds the
400-pixel column (#1325). The word's remaining text continues on the next line.
Four rows fit at the established pitch. An authored string-table entry verifies
the full frame, and ordinary word breaks remain in use.

Five complete foreground masks contain 16638 samples and 3569 foreground
pixels. The regression reconstructs them with the shared detail/client helpers
and compares exact independent FNV-1a receipts from the reference. Both sides
are normalized to RGB565 high bits because the published PNG expands five/six
bit channels to eight bits. The source flag's 716 non-magenta pixels also match
the original exactly at the observed position. Optional exported captures use
the same helpers; no screenshot or source art is a repository fixture.

The screenshot foreground normalizes to `(248,20,16)`. Retail
`SovietLoad=0,235,255` evaluates exactly to `(255,20,20)` before RGB565. The
previous floating-point cancellation made the low components 19, changing the
green channel to 16. Bounded integer HSV ratios retain 20, and retain the exact
36-valued green component in `AlliedLoad=164,255,255`. The shared conversion also
serves Skirmish swatches and house remaps; no simulation state changes.

The five comparisons establish text shape and placement, not full-screen pixel
parity. Text backings, bar fill/gradient, the lower map preview and country-label
backing remain native choices. The reference map was not reliably identified
in the installed active catalog, so its preview bounds/sampling are not inferred.
A single static capture cannot establish progress cadence. Map/save names and
cancellation remain native additions. Actual original startup is still tracked
by #148; this public reference unblocks static measurements without an
unsandboxed original-game run.

The progress bar keeps its 86x11 rectangle. At compact scales it uses a
two-source-pixel outline so the framebuffer sampling retains each edge
(#1307). The bar keeps its one-pixel outline at native size. Both use the
same fill position and completed preparation stages.

The native cancel control occupies `(16,568,160,25)`. Its painted text and
mouse target use the same 800x600 transform as the background. The shared
hit test supplies hover and pressed highlights on front and pause loading
screens (#666). Moving away clears the highlight, and releasing outside
leaves the load active. Escape and right-click also cancel.
Tab draws a two-pixel keyboard underline that stays visible at compact
framebuffer sizes, including fractional scaling (#1161). The Cancel label
names Escape and Enter (#1263). Enter and keypad Enter return to the previous
page, and the underline fits the label inside the existing hit target.
The Cancel label has 16 bitmap rows before that underline, matching retail
`GAME.FNT`. Taller bitmaps use the loading screen's fallback face (#1301).
Authored 16- and 24-row fonts verify the text at 800x600 and 640x480.
A bitmap that cannot fit the complete Cancel label in its 144-pixel inset
uses the fallback face for that control (#1303). The underline measures the
face used for the label. Other loading text still uses the chosen font.

Battle loading uses its own cursor cache for both drawing the pointer and
deciding whether to hide the system pointer (#504). When that cache is empty,
the system pointer remains available. The front or match cache resumes
ownership on the corresponding menu surface. Pointer focus and framebuffer
bounds still govern both paths.

## Verification and remaining limits

The three retail loading compositor checks use the frontend test directory
lookup (#480). A missing path or a regular file configured through
`OPENYR_GAMEDIR` fails before asset loading. An existing directory must
supply the art required by the checks. With the variable unset, an absent
home install still skips.

Set `OPENYR_GAMEDIR` to a supplied install and `OPENYR_LOADING_PROOF` to an
external directory, then run `cargo test -p yr-app loading -- --test-threads=1`.
The retail test exports session, terrain and artwork-stage captures for EB1
and Alamo. Synthetic tests check invalid headers, aspect ratio, missing art,
small surfaces and scaled cancel hits. A controlled-worker test verifies that
metadata for a saved EB1 or Alamo match keeps the pane black until that
worker's preview arrives, and that cancellation rejects later images. Front-flow tests additionally
exercise actual navigation, retry, start, save, restore and return handlers.

The artwork and preview frame are observed from the supplied retail data.
The measured static text and badge positions are listed above. Progress fill,
preview sampling and runtime timing remain uncalibrated. No full-screen
pixel-parity claim is made. A Linux Wine reference attempt did
not reach a usable original window. The first native Xorg capture crossed
isolated IPC namespaces and returned black with Mesa shared-memory errors.
Running Xorg and the native app in one task session resolved that capture
failure. Live screenshots and an eight-second, 60 fps X11 recording exercise
Main Menu, Single Player, Skirmish, loading and match entry through public
pointer input. Compositor exports retain each preparation stage separately.
That Linux session had no output device. Retail images and derived match data
stay outside git.

The macOS follow-up ran the full workspace test suite with the retail install,
strict clippy, formatting, all 19 observer tests and the recursive archive scan.
All passed. The native Main Menu process opened a 48000 Hz stereo F32 audio
device, and a release EB1 frame run reached Lost at tick 5767. Its tick-6000
hash was `752f3f10fc2821e5`, matching the Linux receipt. The actual front-flow
handler test exported cancel/retry, session/terrain/artwork preparation and
match-entry frames; separate source-art captures cover EB1 and Alamo.

The sandboxed window launch could not connect to macOS services. Launching
outside the sandbox reached Main Menu. Screenshot capture still failed with
`could not create image from display`, including outside the sandbox. The
recording attempt produced no usable file. Use the shared-compositor captures
for this run's proof. Live visual inspection, Retina input and audible playback
remain unverified; opening an audio device alone does not verify playback.

The Linux participant follow-up verifies all nine untouched country-map panels
against independent raw 802-byte row and palette traversal, along with selected
bar colors. Real menu handlers cover popup selection, dismissal over Start,
name entry, Short Game, speed, country loading, match entry and restart.
The latest sandboxed original-game probe used the supplied launcher in a
separate Wine prefix. It exited with signal 11, created no windows and yielded
no usable original capture. Automatic approval review rejected an unsandboxed
reference run because it would expose the wider filesystem and inherited
environment. That run was not retried. The later public capture supplies static text/badge measurements without
rerunning that executable. Exact progress style, preview placement and runtime
timing remain uncalibrated; source-pixel checks do not establish runtime parity. #148 tracks the reference startup failure.
