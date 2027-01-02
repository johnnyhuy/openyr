# Sidebar art

For each panel filename, the loader tries a case-insensitive loose file
first, then looks only in the archives for the selected side (#358, #1007).

| Side | Archive order | Radar and palette |
|---|---|---|
| Allied | `SIDEC01.MIX` | `RADAR.SHP`, `SIDEBAR.PAL` |
| Soviet | `SIDEC02.MIX` | `RADAR.SHP`, `SIDEBAR.PAL` |
| Yuri | `SIDEC02MD.MIX`, then `SIDEC02.MIX` | `RADARY.SHP`, `RADARYURI.PAL` |

In the installed expansion the Yuri archive has its own radar and pause
plates. The base archive supplies the gold controls and `SIDEBAR.PAL`.
This lookup applies only to the sidebar. The shared VFS contains duplicate
filenames and cannot choose a side. `GAME.FNT` still uses the global VFS.

A missing name allows the next lookup. If the chosen sheet is corrupt or
has unexpected dimensions or frame count, only that sheet is omitted.
An invalid palette disables the sheets that depend on it. The Yuri radar
can still load without the panel palette and vice versa. Hit boxes and
fallback cells keep the selected layout even when `TAB00.SHP` is absent.
The VFS skips physical empty files and reads overrides when the match loads.

Match setup checks Cancel before sidebar loading, between sheets, after
each batch of four SHP frames and before returning the finished sidebar
(#915). A cancelled load discards partial art. The Yuri radar keeps its
independent palette and archive lookup on retry.
The player catalog prepares cameo pixels and localized names. Computer
catalogs retain their production fields and slot kind tags (#930).
The player catalog caches the top-left 60x48 portion of each cameo canvas
(#965). Smaller images keep their size. Frame offsets and index-zero
transparency are preserved, and malformed frames still omit optional
art. An authored 4096x4096 canvas uses 11,520 cached RGBA bytes. The
sidebar compositor and complete save bytes match the full-canvas path.
Cropped SHP decoding writes directly to the index canvas (#1024). An
authored 4096x4096 RLE frame uses a 2,880-byte decoded canvas before RGBA
conversion. The decoder checks even the last row outside the crop.
The match worker can stop between batches of 16 rows within a cameo
(#1052). A cancelled decode discards the catalog in progress. Missing or
invalid cameos still use the standard slot fallback.

Authored MIX/SHP/PAL fixtures check all three sides at two sizes. They
cover shared names, independent overrides, missing or corrupt archives
and oversized sheets. Replacing sidebar art preserves complete encoded
Session bytes. Set
`OPENYR_SIDEBAR_OVERRIDES_PROOF=<directory>` with
`cargo test -p yr-app --bin openyr sidebar_overrides -- --nocapture`
to export shared-compositor frames. These verify native resolution policy,
not retail pixels, original loader exceptions or physical desktop behavior.

## Retail observations

The installed Allied sheets have these dimensions and frame counts.

| Sheet | Canvas | Frames | Use |
|---|---|---|---|
| `CREDITS.SHP` | 168x16 | 1 | Credit strip |
| `TOP.SHP` | 168x32 | 1 | Top surround |
| `RADAR.SHP` | 168x110 | 33 | Allied emblem and radar transition |
| `SIDE1.SHP` | 168x69 | 1 | Repair/sell and category surround |
| `SIDE2.SHP` | 168x50 | 1 | Two empty cameo pockets |
| `SIDE3.SHP` | 168x26 | 1 | Bottom cap |
| `TAB00.SHP` through `TAB03.SHP` | 28x27 | 5 each | Structure, defence, infantry, vehicle buttons |
| `GCLOCK2.SHP` | 60x48 | 55 | Production-clock coverage |
| `POWERP.SHP` | 12x2 | 5 | Power meter pips |
| `REPAIR.SHP`, `SELL.SHP` | 64x31 | 2 each | Structure service controls |

Index zero is transparent. The first clock frame is empty. Frame 1 covers
2,868 pixels, frame 27 covers 1,444, and frame 54 covers 60. Coverage
strictly decreases from frame 1 through 54. Frame 0 clears the mask.

### Measured positions and production states (#1009, #1010, #1011)

Private offline skirmish captures on The Alamo were compared with decoded
sheets at their native size. Matching opaque pixels gave these origins
relative to the left edge of the 168-pixel panel and the screen top.

| Element | Allied | Soviet and Yuri |
|---|---|---|
| Credits, top, radar, category surround | x = 0, y = 0, 16, 48, 158 | Same |
| Repair and sell | x = 20, 84 at y = 166, 64x31 | x = 33, 85 at y = 165, 52x32 |
| Category buttons | x = 26, 55, 84, 113 at y = 197, 28x27 | x = 20, 52, 84, 116 at y = 197, 32x28 |
| Cameos | x = 22, 85 at y = 228 + 50*n, 60x48 | Same |
| Power pip | 12x2 | 16x2 |

The three pixels between columns and two pixels between rows lie outside
the click targets. Repair and sell ignore transparent corners. `SIDE2.SHP`
repeats behind the grid. The native panel reserves 26 pixels for `SIDE3.SHP`.
The bottom edge still needs comparison across window sizes.

All four tabs showed frame 2 before deployment. The first yard brought up
Structures (frame 1) and unlocked Defences (frame 0) for Soviet and Yuri.
In the Allied and Yuri captures opening an empty page by mouse or keyboard
left the active page alone. Mobile starts enable a tab when it has a visible
order, including a paid order whose factory was lost. Prebuilt matches keep
their full catalogue and selectable tabs.

For each nonzero `GCLOCK2.SHP` index, take the panel palette colour and
the underlying cameo. Halve each separately, rounding down to the RGB565
channel steps (8, 4, 8), then add. Comparing every pixel of the 60x48
cameo gave zero differences for Allied power at mask 12, Allied refinery
at mask 3 and Yuri power at mask 17. The masks were identified by
coverage. This does not establish the exact tick at which each mask starts.
Other building icons on the same page dim to half brightness.

`On Hold` keeps the mask under a shaded label. `Ready` clears the mask.
In the first slot, `GAME.FNT` placed all 183 lit pixels of `On Hold` at
origin (31, 229) and all 148 of `Ready` at (36, 229) in both observed
layouts. The credits string `10000` starts at (70, 2). The measured RGB
text colours were (160, 208, 248) for Allied and (248, 252, 0) for Yuri.
The Soviet panel uses the same gold as Yuri. Unit queues retain their
count above the label.

### Full unit queues (#1924)

A filled unit queue still shows its entries and the current production
clock. An extra click shows "Production queue full". Earlier clicks in
the same tick count towards the limit, and a pending cancellation frees
space. Holding or resuming the active order uses its existing slot.
The limit comes from [MaximumQueuedObjects](rules.md#unit-production-queue-capacity-1924).

### Independent yard queues (#1016)

In a private skirmish on The Alamo, one yard accepted a Bio Reactor on
Structures and a Tank Bunker on Defences. Both clocks advanced and both
orders waited at Ready. Changing pages kept the other order intact.
With a reactor waiting, the first Defences icon had the same brightness
as it did after cancelling the reactor. The former shared queue shaded
2,771 of its 2,880 pixels differently after conversion to RGB565.

| Action | Structures | Defences | Settled credits |
|---|---|---|---:|
| Start Structures first and wait for both orders | Ready | Ready | 9,000 |
| Start again with Defences first and hold Structures | On Hold | Ready | 9,556 |
| Cancel the held order | Empty | Ready | 9,600 |
| Cancel Defences | Empty | Empty | 10,000 |

Each page keeps its own progress mask, ready indication and placement
target. When both orders are ready, either can be placed first. The
[yard crane](shp.md#yard-placement-animation-1210) moves once when
the player places a structure from either page.

OpenYR charges vehicles, infantry, structures and defences in that order
per owner each tick. The two yard queues share power and stall together
without a yard. The observations establish independent progress and
refunds. Payment priority during a credit shortage remains unconfirmed.

### Placement after yard loss (#1559)

OpenYR checks the same owned yard as `Sim::place_produced` before it
offers placement. Another base building can keep the site clear and in
range. It cannot host the order. When the last yard goes, the active
preview and prompt disappear and both pages stop flashing. Paid orders
stay visible as No Yard. Right-click still refunds either order. A
replacement yard restores Ready without charging for the order again.

In the authored test, losing the first of two yards leaves the preview
green at tick 11. Losing the second at tick 12 clears the preview. The
test reloads both orders with zero credits, refunds one and places the
other. This checks command handling. The original game's response to
yard loss and the wording of the label remain unmeasured.

## Presentation and verification

The window and `--frames` use the same panel, coordinates and queue state.
The clock selects frame `1 + floor(done * 54 / total)` while unfinished,
and frame 0 when complete. Whole queue fractions drive it, so credit
stalls and low-power progress use the actual production state. Drawing
never advances the clock or modifies the sim. A paid queue head keeps its
normal brightness beneath the clock even when the balance is below its
full cost. Unavailable unqueued entries dim as before.

Full-power duration in the production tooltip uses the match's selected
10, 15, 30 or 60 ticks per second and rounds up to the next tenth (#877, #951).
The queue still uses the rule-derived tick count and actual power state.

Repair and sell use their authored normal/active sheets and shared input
modes. See [structure service rules and limits](structure-services.md).

Selected tabs use frame 1, available tabs frame 0 and disabled tabs frame 2.
A held left press uses frame 3 when the tab was previously inactive, or frame 4 when it was
already selected. Selection still changes immediately on press. The origin
tab alone gets held art while the pointer remains over it; moving out shows
the normal selected art, and returning before release restores the held art.
Release clears the phase without submitting a world order. Pointer leave,
focus loss, right press, modal cleanup and category shortcuts discard it.
The fallback panel uses a dark top/left inset when tab art is unavailable.
This state is transient View data and does not enter saved matches.

The tab remains the pointer owner while held, including outside its hit box
(#356). World action cursors, prospective hover brackets/health, edge scrolling
and match wheels stay suppressed. Release restores those routes without
submitting a world order; ordinary cancellation also clears ownership. This
shares the existing gesture guards rather than adding a second input clock.
Current attack-target feedback and selected/damaged health retain their normal
policies. See `docs/window-input.md` for authored regression evidence.

Authored five-frame SHP/MIX fixtures exercise all three sides through native pointer handlers and the shared compositor at two
layouts. Exact interior color crops cover both press variants and leave/
reenter/release, while cancellation and missing-art checks preserve complete
Session bytes. `OPENYR_SIDEBAR_PRESS_PROOF=<external-dir>` with
`cargo test -p yr-app --bin openyr sidebar_tab_press -- --nocapture` exports
seven authored compositor frames. No retail bytes are used. The pre-press
variant choice, immediate activation and reentry policy are native policies;
hover transitions, timing and physical input remain open.

### Ready tab and credit counter (#1012, #1013)

Private captures of The Alamo at speed settings 1 and 5 showed the
Structures tab changing after the first power building completed. Matching
the opaque pixels against the installed five-frame sheet gave these states.

| State | Structures visible | Defences visible |
|---|---|---|
| Unfinished | 1 | 0 |
| Waiting for placement | 1 and 0 | 0 and 3 |
| After cancellation | 1 | 0 |

The Allied tab kept changing with the placement outline active. Switching
pages with Q and W in the Yuri match changed the pair without cancelling
the order. The first icon retained its Ready label whenever visible.
The more frequent captures at speed 1 show about 1.3 seconds between
changes. Screenshot overhead and skipped frames limit the timing estimate.
OpenYR uses a twelve-tick half-cycle on the match clock, so a paused match
freezes and a restored match shows the same phase. A held press takes
precedence. The precise interval and phase origin still need calibration.

For the counter, the comparison matched the digit shapes in `GAME.FNT`
to the credit strip. Each observed sequence was an ordered subsequence
of the same integer calculation. Treat each tick as a step towards the
current balance. Divide the absolute difference by eight, round down and
clamp the step to 1 through 143. Stop at equality.

| Starting display | Balance | Samples | Examples in capture order |
|---|---|---|---|
| 0 | 5,000 | 55 | 143, 429, 3,861, 4,331, 4,607, 4,997, 5,000 |
| 0 | 10,000 | 20 | 286, 572, 1,001, 2,145, 7,150, 10,000 |
| 8,978 | 9,200 | 16 | 9,170, 9,185, 9,188, 9,194, 9,199, 9,200 |
| 9,400 | 10,000 | 34 | 9,597, 9,729, 9,817, 9,876, 9,926, 10,000 |

Mobile skirmishes count from zero. Prebuilt sessions start at their existing
balance. A refund immediately restores spendable credits while the digits
catch up. During construction the displayed number fell behind payments
and continued to change after Ready appeared. OpenYR applies the same step
in both directions. The original downward rounding remains unconfirmed.
[Audio](audio.md#credit-counter-576) follows the digits. The
[save envelope](save.md#credit-counter-1013) preserves a partial count.

Picking up a ready structure ends any earlier A attack-move action (#302),
so placing or cancelling that structure cannot leak the action into the next
world click. A new deliberate A press still replaces placement. Ordinary
non-ready production clicks retain their existing mode policy. Native Session
handler checks and synthetic compositor proof are described in
`docs/order-feedback.md`; this does not establish original mode parity.

Credits, queue counts, READY and hover tooltips now use the retail
[Unicode bitmap font](font.md) with measured widths. Localized names,
costs and duration estimates remain available by hovering a cameo.

`retail_sidebar_matches_source_pixels_and_all_clock_phases` independently
decodes the source SHPs. It compares nontransparent top, radar, credit,
button, empty-row and bottom-cap pixels at their actual drawn coordinates.
It checks every coverage pixel of all 55 masks, then every cameo pixel at
all 54 unfinished phases of a real EB1 production queue. It also checks
credit-stall progress, clipped hit boxes and presentation-only state.
Existing sidebar tests exercise all 22 production ids, category changes,
affordability, factory loss, cancellation and paid placement.

```sh
OPENYR_RETAIL_UI_DUMP=/tmp/openyr-sidebar-clock cargo test -p yr-app --lib sidebar -- --nocapture
OPENYR_SIDEBAR_DUMP=/tmp/openyr-sidebar-panels cargo test -p yr-app --test retail sidebar -- --nocapture
cargo run --release -- --frames /tmp/openyr-sidebar-session 1 11 100 300 900 1500 2400
```

Dumps contain retail artwork and stay outside git. The optional loader
requires the observed dimensions and frame counts before decoding, keeping
UI memory bounded. Malformed sheets are skipped independently. Without
retail UI art the panel retains basic fallback drawing and input.

Sidebar tooltips wrap names, prices, queue controls and power totals to the
drawable width using the same advances as their glyphs (#835). The tooltip
keeps its border on-screen at compact sizes. Width and line counts bound
the amount of text drawn, including with fallback fonts. Tooltip rows reserve
at least eight pixels so fallback glyphs from missing characters in a short
bitmap font do not overlap the next line (#838).

## Remaining comparison work

Powered radar now plays the retail transition and shows a live cell-based
minimap with navigation and a camera outline (`radar.md`). Exact transition
cadence, radar colors, scaling and shroud still need comparison. Power-meter
calibration, original repair/sell timing and animations, top-strip controls,
the bottom command bar, pressed-state timing, queue counters, progress
rounding, tooltip layout and scroll controls remain open. See #86.
Other per-file loader exceptions are unsupported. Infantry, building and HVA
cadence, factory doors and overlay depth remain tracked in #6. This slice
does not establish full UI or animation parity.

## Power meter

The original [Red Alert 2 manual, Game Basics / Power, printed page 18](https://www.manualshelf.com/manual/games-pc/command-conquer-red-alert-2/user-guide-english/page-25.html)
describes red as consumption and yellow/green as spare output. The retail
`POWERP.SHP` sheet in `SIDEC01.MIX` contains five 12x2 canvases. Frames 0,
1 and 2 are red, green and yellow; frames 3 and 4 are blue and gray and
remain unused. All 120 source pixels are opaque palette indices. Loading
requires exactly these dimensions and frame count before decoding.

The native panel paints the first three source frames through `SIDEBAR.PAL`
in the left channel of the repeated `SIDE2.SHP` rows, at panel x=3. Pips
start above the 26-pixel bottom cap and advance upward every three pixels,
with two painted rows and one gap. They remain below y=228 and outside
the cameo hit boxes. Windows too short for one complete pip omit the meter.
Missing optional pip art falls back to solid red/green/yellow rectangles.

Output determines the filled height. Consumption colors that filled area
red; the next tenth of generated power is yellow and further spare output
is green. A separate four-pixel demand tick at x=16 is gold when supply
covers demand and red otherwise. Its position can exceed the filled height,
so zero-output shortages remain visible without implying any generated
power. Hovering the channel shows exact output, used power and spare/short
totals. These values come directly from `Sim::power()`, the same per-owner
totals used by production and radar. Enemy buildings never contribute.

The initial range is 400 power and doubles until both totals fit. Levels
round upward to complete pips using integer arithmetic. This scale, the
yellow threshold, demand tick, spacing and hover presentation are OpenYR
policies pending a live original-game comparison under #86. They are not
claimed as observed original formulas. Drawing recomputes levels from the
current state without a UI timer or saved phase, so building placement,
destruction and loaded saves update immediately. It leaves the sim hash
and encoded save unchanged.

The manual also says generator output depends on health. The current sim
keeps each surviving building's full power; #93 tracks observing and fixing
that behavior. The meter reports actual sim totals rather than calculating
a separate presentation-only power balance.

Synthetic tests cover zero output/demand, exact balance, surplus, deficit,
extreme totals, compact-window clipping, fallback art and tooltip bounds.
The retail test compares all five cached frames to independently decoded
canvases and checks every displayed pip against raw source pixels. Normal
production/placement builds two plants, radar and a Battle Lab; destruction
produces partial and zero-output shortages before production restores power.
Enemy power removal leaves player totals unchanged. Every state round-trips
through a save with identical meter pixels. Radar transition phases reset
on load as documented in `radar.md`; they are outside this comparison.

```sh
OPENYR_POWER_DUMP=/tmp/openyr-power-proof cargo test -p yr-app power -- --nocapture
cargo run --release -- --load /tmp/openyr-power-proof/shortage.oyrsave --frames /tmp/openyr-power-shortage <saved-tick> --passive
```

The optional test dump writes sidebar PNGs and scenario saves outside git.
The saved tick is printed with each state so the shared headless renderer
can capture the same match state. Retail artwork must never be committed.

## Production hold

The original [RA2 manual, Building Units and Structures, printed page 19](https://oldgamesdownload.com/manual/command-conquer-red-alert-2-windows-manual-english/)
specifies right-click suspension of an unfinished item, left-click resume,
and a second right-click cancellation that returns its spent credits.
The shared sidebar handlers follow that sequence for the current factory
head. A held head keeps its progress, paid credits and queue position.
Its production clock stays fixed beneath `On Hold`. Hover text explains
resume and cancellation. Drawing preserves complete saved match bytes.
Switching tabs, losing focus or opening a menu leaves the hold intact.

Pending queue controls use the same queue-edit function as simulation ticks,
so rapid hold/resume/cancel clicks before the next tick see earlier intent
without advancing time, charging credits or drawing RNG. Other pending world
commands are outside that preview.

The hold blocks every successor in that factory queue. Other player
factories and enemy production continue normally. Resuming does not queue
another copy, spend the remaining price up front or bypass low-power,
credit or missing-factory stalls. Credits returning or a replacement factory
cannot release the explicit hold. Completed structures retain their READY
placement/cancellation workflow and cannot be held.

For multiple copies, the second right-click cancels the held paid head,
then the next item starts unheld. Right-clicking a different waiting type
retains the existing newest-matching cancellation behavior. These details
are explicit native policies until observed in the original game. The
manual establishes single-item hold/resume/refund, not every queued-copy
case. Hold-specific EVA audio remains a follow-up in #86.

`production::hold_tests` exercises fixed integer payments, head blocking,
factory/owner isolation, idempotent hold commands, factory/credit recovery,
refunds, successor state, hash differences, legacy saves and deterministic
continuation. The retail `production_tests` test uses the live sidebar
handlers and compositor with actual MTNK/GAPOWR recipes on EB1. It checks
paid suspension, continued hold, save reconstruction, resume without a
copy, cancellation, structure hold and READY placement. Set
`OPENYR_PRODUCTION_HOLD_PROOF=<external-dir>` when running
`cargo test -p yr-app --bin openyr production_tests -- --nocapture` to
export tick-labeled full frames, queue receipts and a held match snapshot.
Retail art and snapshots stay outside git.

## Sidebar scrolling

The native sidebar now shows a bounded window of complete two-column rows.
The first row remains at y=228; the 26-pixel bottom cap stays reserved. A
row fits only when its whole 48-pixel cameo lies above that cap. Scrolling
advances by rows without changing original production slot ids. Drawing,
hover details and left/right production handlers use the same visible list.
Empty slots, gutters, partial rows and the cap cannot start builds.

Each category retains its own first row. Changing categories discards partial
wheel input; focus/menu cleanup does the same. The effective offset is clamped
against current category length and framebuffer height for every draw and hit
test. A view with no complete rows shows no cameos or scroll actions. A larger
view shows the top when all entries fit. Wheel input that leaves the visible
row in place preserves the category's remembered row across resizes (#1360).
Scrolling to a different row saves that position. Replacing a match through the
menu resets sidebar presentation state. Save files contain no scroll state.

Overflow adds two native up/down controls inside the bottom cap, aligned
with the cameo columns, at y=height-24, each 60x20 pixels. Gold arrows are
enabled and gray arrows are disabled at their respective bounds. These are
native fallback controls, not sampled retail arrow art. An enabled press moves
one row immediately and retains pointer ownership until release or cancellation
(#422). Holding the original arrow repeats after 350 ms, then every 80 ms, at
most one row per redraw. Delayed redraws cannot produce a catch-up burst. The
held arrow has an inset fill; disabled endpoints retain the gesture without
scrolling. Moving outside that arrow pauses repeats, and reentry starts a fresh
350 ms delay. Moving over the opposite arrow cannot change the held direction.

World hover/action feedback, edge scrolling and wheel input stay suppressed
during the gesture, including outside the panel. Release, right press, pointer
leave, focus loss, modal input, resize and pointer-cancelling shortcuts discard
the hold. Fresh presses recover normally. Category positions and complete saved
match bytes are unchanged; the hold clock is presentation-only. The existing
retail chrome is unchanged when the category fits. These repeat/pressed policies
are native choices. Arrow styling, placement and timing still need original-game
comparison under #86.

During an already-active keyboard pan, redraws and key-repeat events preserve
the held scroll arrow, held tab and fractional sidebar wheel input (#514). A
fresh camera-arrow press still cancels the gesture.

Wheel input over the panel scrolls its category and never changes map zoom,
including over credits, radar, gutters and a non-overflowing category. One
vertical line moves one row. Trackpad deltas accumulate at 50 vertical pixel-delta units
per row. Excess outward movement is discarded at each bound so a
reversal responds without undoing old overscroll. Horizontal-only and
non-finite deltas do nothing. Focus loss, pointer leave, modal menus and
active map/radar drags prevent match-wheel actions. World wheel input retains
zoom behavior. These are explicit native input policies pending calibration.

`scrolling_tests` uses actual app wheel, tab, arrow and production handlers
on retail EB1. It checks every category at zero-row, one-row, two-row and full
heights, both 168- and 800-pixel widths, with byte-exact cameo crops against
the complete panel. Tests cover slot boundaries, offset bounds, category
return, fractional input, focus cleanup, invalid input, hidden READY work,
scrolled Chrono Miner hold/resume and unchanged complete saved match bytes.
The regular stock retail sandbox has no overflowing category at the default
1280x800 framebuffer; the compact proof exercises the same compositor and
handlers at 800x352 and 800x302. Compact logical framebuffers and Retina-aware
resizing use the same geometry and hit tests (`docs/window-input.md`).

The four app interaction tests for scroll reachability, arrow holds, production
queues and order feedback prefer `OPENYR_GAMEDIR` (#510). A missing explicit
directory or missing required asset fails the checks. When the variable is
unset, a missing standard home install still skips them.

```sh
OPENYR_GAMEDIR=/path/to/RA2 OPENYR_SIDEBAR_SCROLL_PROOF=/tmp/openyr-sidebar-scroll cargo test -p yr-app --bin openyr --locked retail_sidebar_ -- --nocapture
```

The optional proof writes tick- and row-labeled compositor PNGs outside git.
Physical mouse/trackpad and Retina behavior still need desktop verification.

The asset-independent `sidebar_scroll` input tests pin exact delay/interval
boundaries at three layouts, long redraw gaps, origin-only reentry, both bounds
and eight cancellation routes. Shared-compositor frames show the held fill. The
retail `retail_sidebar_scroll_hold_repeats_through_the_native_compositor` test
uses EB1 at 800x302, captures rows 1/2/3 through native input and injected repeat
clocks, then releases in the world without submitting an order or altering
complete Session bytes. Its +1000/+1080 ms frames are injected-clock observations,
not wall-clock timing or physical Mac input evidence.

## Category shortcuts

The original [Yuri's Revenge manual, printed page 3](https://gamepedia.cursecdn.com/cnc_gamepedia_en/8/8e/Red_Alert_2_-_Yuri%27s_Revenge_-_English.pdf)
lists Q for Structures, W for Defence, E for Infantry and R for Vehicles.
The native match handler now routes these keys to the same `View::select`
category and row state used by mouse tabs (#323). Each category keeps its
row. Selecting it clears partial wheel input. Shortcuts and mouse clicks
share the availability rules above. Selecting a tab does not
start production, resume held work or pick up a READY structure.

A deliberate unmodified press during an ongoing match cancels old pointer
gestures, placement and repair/sell modes. It retains selected units, assigned
teams, queued commands, camera and attack-move, following the current mouse-tab
mode policy. Old mouse releases cannot issue an order after the shortcut.
The dispatcher interrupts team/type double-press timing. Repeats, synthesized
or unfocused input, tracked Shift/Control/Command chords, absent maps/matches
and ended matches cannot switch categories. Menu routing precedes the match
shortcuts, so save/player name editors retain ordinary Q/W/E/R text input.

The manual establishes the mappings. Modifier, gesture/mode cleanup, empty-tab
and repeat behavior are explicit native policies pending original comparison.
Authored Session regressions compare twelve complete keyboard/mouse compositor
frames at three layouts, exercise 48 key/mode/layout cleanup cases and 44 guard
cases, preserve READY work and byte-exact saved Sessions, and check compact
row restoration and wheel-fraction reset. Set `OPENYR_CATEGORY_KEYS_PROOF`
when running `cargo test -p yr-app --bin openyr sidebar_keys -- --nocapture`
to export four fallback frames and state receipts. No retail artwork is used.
Retail pixels, original transition timing and physical Mac/Retina delivery
remain unverified in these checks.
