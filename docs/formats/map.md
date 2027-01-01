# Maps (`.map` / `.mpr` / `.yrm` / `.mmx`)

A map is an INI text file whose terrain is packed binary carried as base64
in numbered INI lines. Parsed by `yr_formats::MapFile`
(`crates/yr-formats/src/map.rs`); compression in
`crates/yr-formats/src/compress.rs`; tile artwork resolution in
`crates/yr-formats/src/tileset.rs`.

## Evidence

All figures below were measured on the retail install
(`~/Games/RA2YR/.../Westwood/RA2`) on 2026-10-17:

- 234 maps across `multimd.mix`, `mapsmd03.mix`, `expandmd01.mix`,
  `maps01.mix`, `maps02.mix` parse with zero errors
  (test `all_retail_maps_parse_and_align`).
- Coordinate conventions cross-checked against the parsed cells: all
  92,491 `[Terrain]` entries, all 143,068 non-empty overlay cells and all
  13,969 placed structures in the original three-archive probe land on an
  iso tile under the `(x, y)` reading below; the swapped reading does not
  (probe since replaced by the retail test above).
- Temperate tile-set totals match map usage exactly (below).

## Pack sections (general)

`[IsoMapPack5]`, `[OverlayPack]` and `[OverlayDataPack]` share a container:
their INI lines are numbered (`1=`, `2=`, ...), concatenated in numeric
order and base64-decoded (standard alphabet, whitespace ignored). The
decoded bytes are a chunk stream of `u16le in_size, u16le out_size,
in_size bytes`; each chunk decompresses independently to exactly
`out_size` bytes and the results are concatenated. `[IsoMapPack5]` chunks
are LZO1X ("format 5"); overlay chunks are Westwood LCW ("format 80").
Both decoders require exact input consumption and exact output size.

## `[IsoMapPack5]`: terrain cells

Decompressed layout: a sequence of 11-byte entries followed by a 4-byte
zero trailer. Every retail map satisfies `(len - 4) % 11 == 0` with a zero
trailer; the parser rejects any other shape. Entry layout:

| Offset | Type | Meaning |
| ------ | ---- | ------- |
| 0 | u16le | cell x |
| 2 | u16le | cell y |
| 4 | i32le | global tile number; -1 (and 65535) = clear cell |
| 8 | u8 | subtile: cell index inside the tile's TMP template |
| 9 | u8 | height level (0–12 in retail) |
| 10 | u8 | reserved; 0 in all 3,923,804 retail entries |

Zero-coordinate entries are padding and are dropped. Retail maps contain
no duplicate `(x, y)` cells, which the parser uses as a size cap (at most
one entry per 512×512 grid cell).

## Overlay packs

`[OverlayPack]` and `[OverlayDataPack]` each decompress to exactly
512×512 = 262,144 bytes (all 468 retail packs do; the parser rejects other
sizes). Cell `(x, y)` is at `x + y * 512`. `0xFF` in `[OverlayPack]` means
no overlay; the matching `[OverlayDataPack]` byte is the overlay frame.

## Other sections

- `[Map]`: `Theater=` (e.g. `TEMPERATE`), `Size=` and `LocalSize=` as
  `x,y,width,height`.
- `[Terrain]`: key is `y * 1000 + x` (so `key % 1000 = x`), value is the
  terrain object type (trees etc.).
- `[Structures]`, `[Units]`, `[Infantry]`, `[Aircraft]`: numbered lines
  `owner,type,health,x,y,...`; the facing field (0–255) sits at index 5
  for structures/units/aircraft and 7 for infantry.

The preview, automatic starts, and terrain decorations use checked decoding
of packed cell IDs (#862). The decoder requires an unsigned value and a
row that fits in a `u16`. A malformed coordinate is skipped before it can
become a decoration or a starting cell.

### Map-wide lighting

`[Lighting]` can supply an `Ambient` multiplier and `Red`, `Green` and
`Blue` channel multipliers (#892). OpenYR multiplies each RGB sample by
ambient and that channel's multiplier, truncates fractions and caps at 255.
Missing, malformed and negative factors default independently to 1.
Alpha and black shroud pixels retain their values.

Map previews and matches light each layer before blending it. Terrain,
effects and buildings use world light where no local settings apply. The
sidebar, health bars, order markers and supplied thumbnail colours stay
independent. Authored tests cover map scales 1, 2 and 4.

### Terrain light

On Hail Mary, raised ground outside lamp range brightens by about one
palette step per height level. The map sets `Level=.039`. On The Alamo
the height is constant near the opening vehicles, but the paving gets
brighter towards the post at (64, 13). Two private offline tests used
the same terrain with ambient .68, RGB (.68, .8, 1) and `Level=.057`.
At height 2, `Ground=.06` gave band 19. With `Ground=0` and a green
post at (64, 78), the brightest channel grew to about 1.53 times its
unlit value. The post used radius 4000, intensity .01 and tint
(.01, 1.5, .01).

OpenYR estimates tile brightness as `Ambient - Ground + Level * height`.
Add the intensity and each tint from the [same falloff](#local-building-light)
at the tile coordinate. Use signed offsets for `Ground` and `Level`,
with zero for missing or malformed values. Accumulate tint in thousandths.
Clamp the strongest channel to 1 through 2, multiply brightness by that
peak and truncate to 26 steps per unit. Divide each channel by the peak
and round down to multiples of .032, except for neutral white. Apply the
result to the six-bit terrain palette and round the RGB565 values for display.

The diamond, extra pixels and covered ground used by shroud share one
palette per tile. Maps without posts or height and ground adjustments
use a single palette. With an explicit non-negative ambient value and
neutral RGB factors, use the [full light band](#uniform-neutral-ground).
Otherwise keep the map-wide colours. The renderer caches up to 256
terrain palettes and limits a map to 67,108,864 tile and post pairs.

The comparison uses the same terrain coordinates before and after #892.
For each cell with at least 400 ground samples, compare the green channel
of the unlit texture with the offline image. Keep cells with Pearson
correlation above .90 to reduce obstruction by units and shroud. Count
pixels whose three channels match at RGB565 precision.

| Offline sample | Cells | Pixels | Before | After |
| --- | ---: | ---: | ---: | ---: |
| The Alamo | 147 | 130,131 | 10,253 | 104,724 |
| Hail Mary | 85 | 103,161 | 5,010 | 101,104 |
| Green post test | 318 | 286,197 | 5,211 | 219,879 |
| Ground offset test | 306 | 275,381 | 61,325 | 266,796 |

Five of those Hail Mary cells are raised. Of their 7,424 samples, 941
matched before and 7,070 after. The fit still misses some transitions
between brightness bands (#1031). The measurements exclude the sidebar
and do not establish the lighting of overlays, moving lights or scenery.

### Uniform neutral ground

Fully visible ground uses the last step of the
[partial shroud calculation](radar.md#partial-shroud-on-ground) (#1080).
At ambient 1, truncating 1/26 to six decimal places before multiplying
by 26 gives .999986. Apply this gain to the six-bit palette samples
shifted left by two, then keep the upper 5, 6 and 5 bits. For example,
the authored entry (54, 46, 28) gives (208, 180, 104). At ambient .75
the full band is 19. Missing or invalid ambient values leave the
existing map-wide palette in place.

The private sight-ten captures exposed 64 complete flat cells per scene,
inside the sight-six edge and outside the central three by three. All
57,600 samples repeated within each scene. Count exact RGB matches across
all cells, including [different textures](#repeated-ground-tiles). The
Alamo controls omit light posts and set all three colour factors to one.

| Scene | Ambient | Matches before | Matches after | Mean error before | Mean error after |
| --- | ---: | ---: | ---: | ---: | ---: |
| EB1 | 1 | 0 | 46,491 | 11.7094 | 6.1000 |
| The Alamo | 1 | 0 | 52,017 | 8.9092 | 2.9332 |
| The Alamo | .75 | 0 | 52,017 | 8.2316 | 2.1816 |

To isolate the light from the texture, keep cells whose green channel
before the change correlates above .95 with the sight-six capture.
At sight ten, all 45,900 samples on EB1 and 51,300 in each Alamo control
then match. At sight six, a few pixels at the ends of the diamond rows
change even when the cell has no hidden neighbours (#1082).

### Local building light

Private offline frames on The Alamo show different colours for the same
unit palette entries on nearby buildings (#892). The map places seven
invisible light posts. Its `INGALITE` override sets `LightVisibility=4000`
and `LightIntensity=0.5`. On the office at (70, 37) the original roof has
no orange terrain tint. At (70, 42) another office uses the same source
colour at a higher brightness.

| Building | Foundation origin | Palette entry | Captured RGB | Light level |
| --- | --- | --- | --- | --- |
| Office | 70, 37 | 72 | 115, 117, 90 | 27 |
| Second office | 70, 42 | 72 | 140, 138, 107 | 32 |
| Oil derrick | 71, 31 | 64 | 206, 206, 181 | 26 |
| Construction yard | 65, 20 | 56 | 66, 65, 66 | 33 |

OpenYR estimates each post's contribution by linear falloff from its
cell to the building origin, at 256 leptons per cell. Outside the radius
the contribution is zero. Sum the contributions with ambient brightness,
multiply by 26 and truncate. A gain of 0.03844 per level fits all four
samples after six-bit scaling and RGB565 conversion. The constants are a
fit to these observations. For team shades, see the [SHP observations](shp.md#team-colours).

The preview and live SHP layers share that calculation. The layer cache
includes brightness so identical buildings can share a decoded frame
where the light matches. A post marked `InvisibleInGame` contributes light
without drawing a sprite, fallback marker or radar contact (#968).
The model uses map placements at load time. Building light at other
elevations, coloured or moving sources and other ambient settings still
need comparison.

### Mobile unit lighting

The installed rules set `ExtraInfantryLight`, `ExtraUnitLight` and
`ExtraAircraftLight` in `[AudioVisual]` to 0.2 (#942). In one local
capture on XMP29U2, the map has ambient 1 and RGB factors 1, 0.8 and
0.68. A standing E1 at heading 32 has 219 opaque body pixels outside
the house ramp. All 219 match the capture with the same gain of 1.192
on each six-bit channel. Truncate the scaled levels, clamp at 63,
drop the lowest bit of red and blue and round each RGB565 level to
the nearest eight-bit display value. The other 29 opaque pixels use
the house ramp. All 29 match after the team colour correction (#534).

For a positive class setting without a local sample, OpenYR estimates
the gain as `Ambient + 0.96 * extra` and skips terrain RGB factors.
Missing, invalid and non-positive settings fall back to world light.

### Local vehicle light

In two offline matches, start in slot 2 as Yellow. Compare the five
standing MTNKs at heading zero before issuing orders. Register the
848-pixel body mask from [the ground comparison](vxl.md#vehicle-body-coverage)
at the same offset from each vehicle centre. Both maps have ambient 1
and the rules give vehicles an extra 0.2.

The nearest invisible post on The Alamo is at (64, 13), with intensity
0.5 and radius 4000. On Hail Mary the nearest post is at (84, 73), with
intensity 0.2 and radius 5000. Apply the [building falloff](#local-building-light)
at the vehicle's cell. Add the extra light before multiplying by 26
and truncating to a whole level. For example, the post at (64, 13)
gives level 37 at (69, 20). Rounding the ambient and post first would
give 36 after adding the class bonus. All 848 observed pixels match
the level 37 vehicle at (61, 20).

The table uses the 814 common opaque body pixels at the fixed alignment.
Reduce both images to RGB565, clear the unused low bits of each channel
and average the three channels over those pixels. Before #976 and #979
OpenYR yielded 95.47 at every position.

| Map | Cell | Level | Observed mean | OpenYR mean |
| --- | --- | ---: | ---: | ---: |
| The Alamo | 61, 16 | 40 | 123.31 | 120.18 |
| The Alamo | 61, 20 | 37 | 116.01 | 112.84 |
| The Alamo | 61, 24 | 34 | 107.55 | 104.98 |
| The Alamo | 69, 20 | 37 | 116.01 | 112.84 |
| The Alamo | 69, 16 | 39 | 120.58 | 117.47 |
| Hail Mary | 85, 57 | 32 | 101.48 | 98.76 |
| Hail Mary | 85, 61 | 33 | 104.51 | 101.90 |
| Hail Mary | 89, 57 | 31 | 98.35 | 95.72 |
| Hail Mary | 93, 61 | 32 | 101.48 | 98.76 |
| Hail Mary | 93, 57 | 31 | 98.35 | 95.72 |

Moving from (93, 61) to (93, 59) on Hail Mary changed 598 of the 848
original pixels. All 848 matched the stationary level 31 vehicle at
(93, 57). Returning to the starting cell at heading zero restored
all 848 colours.

The mean absolute error of the ten site averages fell from 13.29 to
2.85. Taking absolute differences per pixel and channel before averaging
gives 44.16 to 43.69. The surface colours still differ substantially
(#945). The ten sites informed the fit. Other ambient values, heights
and coloured sources need independent measurements.

The preview samples the placed cell. The match samples the cell under
the interpolated ground anchor for both drawing passes. The cache uses
the light level, so two cells at the same brightness share a pose.
Building and vehicle levels share the unrounded field at a cell. The
shadow marker, interface and simulation receive no local colour change.

### Initial unit facing

Map-authored vehicles, infantry and aircraft now initialize their simulation
heading from the parsed facing field (#350). `MapObject::initial_facing`
retains the parsed optional u16 for tools while supplying a bounded byte:
missing, nonnumeric, negative or out-of-u16-range text becomes zero. Parsed
u16 values above 255 saturate at 255. This is native malformed-input policy,
not an original-game claim.

The byte uses the existing native movement convention: zero points along cell
-y, 64 along +x, 128 along +y and 192 along -x. Setup applies it through
`SetMapUnitFacing` without advancing a separate tick or changing ids, health,
ownership, positions or orders. Generated and produced units retain their
existing default heading. Missing simulation ids are ignored.

Static and live voxel units preserve the full heading byte through the
shared model rotation (#881, see `vxl.md`). SHP units still select a screen
octant, the corresponding standing or Ready frame and its shadow. Buildings
keep their existing rotation. The authored tests check static and live
pixels and ground anchors. Original compass calibration remains open.

### Live map-unit art

Match backgrounds omit supported vehicle, infantry and aircraft bodies/shadows
so the ordinary live compositor can draw their current position, heading and
animation, and stop drawing them after destruction (#351). Static inspection
and chooser previews retain the full map image. A shared per-type preflight
drives background exclusion and SpriteBank eligibility, avoiding a second live
body over unsupported baked art.

Preflight checks the initial VXL pose against the sprite size limit across
all rotations. It checks all eight screen directions for SHP units. These
must be readable native `.SHP` files with positive dimensions at most 512x512,
at most 4096 frames and decodable standing/fallback bodies and shadows.
Theater-only SHP units are not yet resolved by the live unit path, so they keep
the static fallback. Missing, malformed or unsupported art retains its earlier
static representation; its lifetime is not dynamically reconstructed. If the
whole live bank is unavailable, map units degrade to ordinary markers.

Setup records original house names against stable unit ids and kind tags as
presentation metadata. Neutral map units retain those colors after movement
and save/load; changed ownership uses the normal owner's colors. New or
mismatched kinds cannot inherit an unrelated map-house remap. This metadata
never enters simulation snapshots or setup fingerprints and is rebuilt from
the source map on load. No schema, commands, RNG or save compatibility changes.

Authored public-session/native composition tests cover healthy and damaged
SHP/VXL units, motion, restored state, ownership and destruction at two layouts.
Opaque and fractional body pixels plus source shadows are checked against
ground pixels; overlapping shadows darken once. Supported original/moved body
neighborhoods return to the background after removal. Drawing preserves exact
match bytes and pending input. Retail data, original layer/depth calibration,
all future HVA poses, original cadence and physical Mac/Retina remain unverified.

### Initial structure health

New native sessions keep a pre-placed structure's full type `Strength` as
`max_hp` and apply its map health only to current HP (#346). The scenario
command `PlaceMapBuilding` computes `Strength * min(health, 256) / 256` with
i128 intermediate arithmetic and integer truncation. Missing Strength defaults
to 500; Strength is bounded to the existing snapshot range 1..=i32::MAX.
Zero or a fraction rounding below one starts at one HP, retaining a living
structure and its footprint. Values
above 256 mean full health. These bounds are explicit native policies, not
claims about original-game handling of malformed inputs.

For Strength 100, health 256 starts at 100/100, 128 at 50/100, and 1 or zero
at 1/100. The existing half-health damaged-art predicate, health pips, generator
output and repair read this preserved maximum. Normal scenario placement and
player production retain their existing full-health paths.

Authored setup tests parse structure rows and exercise native hover feedback,
damaged-animation selection and exact match save/load. Integer boundary tests
include maximum u16 health and i64 Strength. Retail/original health calibration
did not run for this change. See [save.md](save.md) for compatibility.

### Initial vehicle, infantry and aircraft health

Session setup now applies each parsed `[Units]`, `[Infantry]` and `[Aircraft]`
health field after spawning that map object (#349). `SetMapUnitHealth` uses the
same bounded integer policy as structures: current HP is the type maximum times
the fraction over 256, truncated to at least one. Overfull fractions become
full health, Strength uses 1..=i32::MAX, and missing unit Strength still defaults
to 100. Zero map health retains a living object at one HP. These malformed-input
bounds are native policy rather than original-game observations.

The scenario command retains type, owner, id, locomotion, position, facing and
orders. Generated starting units and production do not use it. Applying 256 to
a supported full-health spawn produces identical simulation bytes, including
tick, RNG and events. Missing unit ids are ignored. No presentation state or
new snapshot fields are added.

Authored public setup tests cover all three sections, full/half/low/zero/overfull
values and exact match roundtrips. Native health rows and Attack previews are
checked for all three classes at two layouts without changing Session bytes.
A 50-damage hit kills a 50/100 unit identically before and after save/load.
Retail appearance and original handling of malformed health remain unverified.

## From tile number to artwork

The theater INI lists `[TileSet0000]`, `[TileSet0001]`, ... (scan stops at
the first missing number). A set's files are `<FileName>01`,
`<FileName>02`, ..., `<FileName>NN` (`TilesInSet = NN`) with the theater's
tile extension. Global tile numbers are assigned cumulatively in set
order; sets with `TilesInSet = 0` occupy no numbers. The map cell's
subtile byte indexes `TmpFile::tiles` of that template.

Per-theater files (resolved through the `yr-assets` VFS; YR `*md.ini`
wins over the RA2 original where both exist):

| Theater | Tile-set INI | Palette | Ext |
| ------- | ------------ | ------- | --- |
| TEMPERATE | `temperatmd.ini` / `temperat.ini` | `isotem.pal` | `.TEM` |
| SNOW | `snowmd.ini` / `snow.ini` | `isosno.pal` | `.SNO` |
| URBAN | `urbanmd.ini` / `urban.ini` | `isourb.pal` | `.URB` |
| DESERT | `desertmd.ini` | `isodes.pal` | `.DES` |
| LUNAR | `lunarmd.ini` | `isolun.pal` | `.LUN` |
| NEWURBAN | `urbannmd.ini` | `isoubn.pal` | `.UBN` |

Check: the temperate sets total 838 files (tiles 0–837), and 837 is
exactly the largest tile used by the 96 retail temperate maps. The retail
test `tileset_index_resolves_a_real_map` resolves every tile of
`EB1.MMX` to a readable TMP whose template contains the referenced
subtile.

### Repeated ground tiles

An optional letter between the number and the extension selects another
appearance of the same ground. It does not consume a global tile number.
Across six installed theatres the numbered templates with alternatives
had one, three or seven extra files. A suffix alone does not establish
that two templates are interchangeable. Some have different heights,
terrain classes or projecting pixels.

OpenYR tries A through Z in order, skipping gaps and malformed files.
The base must load. Only flat templates without projecting or damaged
art qualify. Dimensions, occupied subtiles, positions, terrain classes,
heights, depth and transparent pixels must agree. For optional files
the decoded layer limit is the input length, with a further 16 MiB per
load for input bytes and tile tables. Numbered files take precedence.
The simulation uses the base terrain and ramp values.

The [shroud checks](radar.md#partial-shroud-on-ground) supplied two
independent starts per map. The ground repeated across starts. For file
identification, use the fully revealed neutral view and require all 900
RGB565 samples of a cell to match. The initial 96 cells and an additional
278 across EB1 and The Alamo gave these counts (#1077). Another 27
cells did not identify a file and are excluded.

| Available files | Cells | Base alone matched | Selected file matched |
| --- | ---: | ---: | ---: |
| 1 | 136 | 136 | 136 |
| 2 | 99 | 51 | 99 |
| 4 | 40 | 10 | 39 |
| 8 | 99 | 16 | 16 |

Two choices alternate with the parity of the sum of the map coordinates.
The preview, match and radar use the same world coordinates, independently
of camera position, render scale and simulation seed.

### Four choices on three-cell strips

The initial column cycle missed EB1 (34, 70). To separate the two axes,
place flat strips in both orientations on a neutral map. Leave gaps at
known positions so the strip starts can be located independently of the
camera. Repeat with the starts staggered through all three offsets. Use
the map number and subtile to disambiguate identical pixels shared by
different templates. Require all 900 samples to agree on two captures.

For a 1 by 3 strip, use the map coordinates on the first cell. For
subtiles 1 and 2, replace y with the integer quotient of (y - subtile)
by three. For a 3 by 1 strip, do the same on x instead. The file index
is the low two bits of x XOR negative y, counting the base as zero.
Only flat, compatible strips with four choices use this rule (#1079).

| Sample | Column cycle | Strip rule |
| --- | ---: | ---: |
| 1 by 3 | 75 / 281 | 281 / 281 |
| 3 by 1 | 76 / 287 | 287 / 287 |
| Staggered 1 by 3 | 75 / 284 | 284 / 284 |
| Staggered 3 by 1 | 64 / 286 | 286 / 286 |
| Earlier EB1 and The Alamo roads | 39 / 40 | 40 / 40 |

All 99 earlier two-choice controls still match. These counts compare
the selected file for each cell. The final image also depends on light,
shroud and any objects covering it.

### Eight choices across launches

Within one launch, sand, paving and grass shared an eight by eight
repeat after aligning the views. Replaying the same neutral EB1 input
in another process changed the file at 46 of 55 identified eight-choice
positions. The 26 two-choice and 11 four-choice positions all repeated.
The comparison used only positions with matching numbers and subtiles.

This rules out a single fixed arrangement for both runs. The source of
the variation remains unknown (#1079). OpenYR keeps its own balanced
eight by eight repeat stable across reloads. Changes of the numbered
template at boundaries between ground types are separate (#1085).

## Edges between flat surfaces

The theatre INI pairs each of `RoughTile`, `SandTile`, `GreenTile` and
`PaveTile` in `[General]` with its `ClearTo...Lat` setting. These are
set numbers. Use the same cumulative numbering as the filename index.
A pair names one fill template and a set of sixteen borders. Decorative
paving in `MiscPaveTile` joins paving and keeps its own image.

For a fill or a border, inspect the four original neighbours. A fill and
all its borders belong to one surface. Add the following values for
neighbours outside that surface (#1085).

| Neighbour | Value |
| --- | ---: |
| y - 1 | 1 |
| x + 1 | 2 |
| y + 1 | 4 |
| x - 1 | 8 |

A zero sum selects the fill. Otherwise the sum is a zero-based offset
into the border set. For example, open sides at y - 1 and x + 1 select
the fourth file. The two-choice parity rule still applies after this
step. Diagonal cells do not contribute.

Five neutral grids in Urban and Temperate covered all sixteen patterns
on each grid. The comparison used 1,868 cells with 900 stable samples
each across two offline captures. Of these, 1,352 showed borders and
170 were decorative paving. Compare the expected pixels directly as
some grass and paving files have identical contents. A file name
cannot always be inferred from the pixels alone.

OpenYR limits this to complete, level neighbourhoods and compatible
single-cell artwork. Incomplete sets, duplicate coordinates, missing
files, ramps, height changes and projecting artwork keep the map's
selection. Additional files share the optional terrain budget after
the map references. Preview, battlefield and radar use the visual
result. The original terrain class and overlays still drive gameplay.

## Rendering geometry (verified)

`mix-dump render-map <gamedir> <map> <out.png> [scale]` draws terrain:
cell `(x, y)` at level `h` has its 60×30 diamond centred at
`((x - y) * 30, (x + y) * 15 - h * 15)`, painted in increasing `x + y`
order; a template's extra overlay is placed relative to the tile's
diamond inside the template. Rendered retail maps show continuous roads,
cliff faces aligning with their tops, and shorelines closing, confirming
the 15 px-per-level step and the extra placement.

Objects use the same painter order. The default SHP anchor is the cell
centre.

- The overlay type indexes `[OverlayTypes]` in `rulesmd.ini`.
  `[OverlayDataPack]` supplies the frame. Ore and gems with `Tiberium=yes`
  use the theater object palette (`TEMPERAT.PAL`, `SNOW.PAL`, `URBAN.PAL`,
  `DESERT.PAL`, `LUNAR.PAL` or `URBANN.PAL`). See
  [resource overlays](#resource-overlays) for image selection and placement.
  Wall overlays (`Wall=yes`, verified on `GTWALL.SHP`, `NTWALL.SHP`,
  `GGFWLL.SHP` and `GAFWLL.SHP`) use the theater unit palette (`UNIT*.PAL`),
  carry 96 frames (3 damage stages of 16 N=1/E=2/S=4/W=8 connection masks
  plus 48 shadow frames in the second half), have zero house-remap pixels
  (no palette indices 16 through 31), anchor with the 1x1 building canvas
  offset `(0, -HALF_H)`, and resolve `NewTheater=yes` through the same
  theater-letter, generic `G`, plain fallback as buildings (`GAFWLL` uses
  `GGFWLL.SHP` outside snow and `GAFWLL.SHP` in snow). Match backgrounds
  skip `Wall=yes` overlays so live rendering tracks placed, damaged and
  destroyed walls dynamically. Other fences and props still use the ISO
  palette, unverified.
- `[Terrain]` objects (`TREE01` etc.): same theater-extension SHPs,
  frame 0, theater palette.
  Ore drills are the exception. EB1 places `TIBTRE01`, `TIBTRE02` and
  `TIBTRE03` as terrain. All three have `SpawnsTiberium=yes` in the
  retail rules. Frame zero of their urban SHPs resolves to metal and rust
  with `UNITURB.PAL`. The same indices produce blue and green speckles
  with `ISOURB.PAL`. Ordinary trees still use the ISO palette.
- Placed infantry/aircraft: `<Image>.SHP` (`Image=` from `rulesmd.ini`,
  defaulting to the type ID) with the unit palette, frame from facing
  (`facing / 32`). Infantry art sequences need `artmd.ini` sequence data
  for correct poses; frame selection here is approximate.
- For placed structures, frame 0 and its shadow in the second half of
  the SHP share the [top vertex of the first tile](shp.md#building-canvas-position-1021).
  The art `Foundation=` dimensions set drawing depth. Palette indices
  16-31 use the owner's `Color=` name resolved through the `[Colors]` HSV
  table in `rulesmd.ini`.
- Voxel vehicles are drawn from their VXL body + `TUR`/`BARL` parts:
  orthographic iso projection rotated by facing, owner-colour remap,
  flat shading. Authored bounds and the first HVA pose now place each
  limb with fixed scale and a ground anchor (#73). Animated HVA poses and
  normal-table lighting remain open; voxel aircraft use the same path.

Building art resolution (found 2026-10-17 by matching SHP canvas
sizes and filename hashes across the retail archives): for
`NewTheater=yes` art, the filename's second character is the theater
letter, via `T` temperate, `A` snow, `U` urban, `D` desert, `L` lunar,
`N` new urban (e.g. civilian `CALAB` -> `CTLAB.SHP` in `ISOTEMP.MIX`,
`CULAB.SHP` in `ISOURB.MIX`). Player buildings often have no theater
variant; the generic `G` variant in `GENERIC.MIX` is the fallback
(`GACNST` -> `GGCNST.SHP`; snow uses the plain `A` name in `SNOW.MIX`).
The renderer tries theater letter, then `G`, then the plain name.

### Resource overlays

Across The Alamo, Hail Mary, XEB1 and XEB2, all 1,447 ore and gem cells
name either `TIB01` or `GEM01`. The name identifies a family. On flat
ground the image number is `1 + (x * y) % 12` in absolute map cells.
For example, (62, 32) selects `TIB05` and (63, 32) selects `TIB01`.
Both use frame 11. The sampled urban files have 24 frames, with the
density images in the first 12. The renderer falls back to the named file
when a variant is missing. An explicit replacement image keeps its own
placement and lighting.

Offline skirmishes on The Alamo used a lone starting vehicle with sight
18 near each field (#1044). Align on the cell centre and compare each
opaque index to its theater object colour with the high 5, 6 and 5 bits
retained. The centre of the 60 by 60 canvas is 12 native pixels above the
cell. Terrain RGB factors and ambient light did not change these colours.
A second run changed ambient from 1 to 0.60 and RGB factors from
(1, 0.80, 0.68) to (0.45, 1, 0.75). The ground darkened in both fields.

The sampled ore rectangle starts at (-226, -8) from (64, 29) and spans
206 by 138 pixels. The gem rectangle starts at (-320, -65) from (62, 59)
and spans 182 by 122. The table counts exact matches to the predicted
resource palette in the union of the opaque masks. The rectangles include
any scenery or shadows obscuring those samples.

| Field | Opaque positions | Offline normal | Offline dim |
| --- | ---: | ---: | ---: |
| Ore | 8,743 | 8,365 | 8,329 |
| Gems | 3,684 | 3,681 | 3,683 |

The drill at (64, 34) uses the unit palette. Raising the canvas 16 pixels
matched all 882 body samples at full light in three captures (#1049).
With ambient 0.60, level 15 and a gain of 0.03844 per level matched all
882 in two captures. The third matched 881. The renderer moves the body
and shadow together, keeps the original palette steps at level 26 and
uses the same placement for the three standard drills. Other drill types,
theaters, slopes and local light sources need separate measurements.

The live renderer gives each deposit a separate scenery slot (#1048).
Taking the last bail hides the slot and restores the ground in the
stationary viewport. A drill on the same cell keeps its own slot.
A non-empty deposit retains the authored density frame. The simulation
still uses its existing bail counts. Intermediate depletion and regrowth
have not been calibrated.

## Terrain classes for the sim

`yr_sim::terrain` maps the TMP `terrain_type` byte to ground classes.
Dominant value per tile-set filename prefix on the retail corpus
(temperate/urban/snow, measured 2026-10-17): 9 = water, 10 = beach,
11 = paved, 12 = road, 13 = clear, 14 = rough, 15 = cliff. Note the
iso tile coordinates run past the map's `Size=` rectangle, so a sim
grid must span the tile extents, not the rectangle.

### Land movement on a flat course

The [barracks route](radar.md#infantry-leaving-the-barracks) first
exposed a speed difference on rough ground (#1056). The installed
rules contain an older, commented set of rough rates. The active
sections give foot and track 100% on clear ground, rough ground and
roads. Beach gives both zero.

For #1058, private offline skirmishes used a level urban course with
one starting vehicle, no escorts and game speed 5. Each run repeated
one horizontal screen crossing on a single surface. The table uses
the centre of the yellow vehicle pixels and the screenshot write times.
A straight line fitted between screen x=740 and x=1240 excludes the
initial turn and final stop. These short samples measure relative pace.

| TMP byte | Urban sample | Rule | Samples | Pixels per second |
| --- | --- | --- | ---: | ---: |
| 13 | CLEAR01 | Clear | 4 | 139 |
| 14 | ROUGH01 | Rough | 4 | 140 |
| 11 | PAVE01 | Road | 4 | 145 |
| 12 | DROADC01 | Road | 4 | 142 |
| 14 | ROUGH01 | Rough at 50% | 7 | 72 |

On a second course, orders to the centres of three-by-three patches
of types 11 and 12 left the vehicle stationary with road movement
disabled. It moved onto type 14. Disabling rough movement reversed
that result. A move cursor appeared over both the shore (type 10)
and water (type 9), but the vehicle stopped on land. Raising beach
rates to 100% did not let it enter the shore. The precise choice of
bank cell varied. The engine still uses its deterministic ring search
for nearby ground. Infantry shore access follows the installed rules.
The trials did not measure swimmers, ships or amphibious units.

New matches resolve each dry surface's Foot, Track and Buildable
keys after map overrides. A missing or invalid rate outside zero to
one falls back to full speed. Zero blocks that movement class.
Route search and travel use the same fixed-point rate. Slowed units
distribute fractional strides over simulation ticks so a half-speed
diagonal can alternate between five and six units per axis (#1061).
On the ten-cell diagonal from (60,60) to (70,50), OpenYR reached
all four default destinations on tick 242 and the half-speed one on
tick 476. These are simulation ticks, independent of screenshot times.

The saved grid owns its movement rules. Older snapshots keep the
fixed costs or their infantry-only override. If initial placement
differs, loading retries the old layout against the saved setup key.

## Hostile-input posture

Chunk headers, counts and sizes are never trusted: decoders bound output
by the declared per-chunk size and require exact size matches. Before
decoding each chunk, the map parser checks the aggregate output limit
with checked arithmetic (#807). The terrain pack allows up to 262,144
eleven-byte records plus its four-byte zero trailer. Each overlay pack
allows exactly 262,144 bytes. The final entry and trailer checks still
apply.
Unit tests cover truncated chunks, lying chunk sizes, a corrupted iso
trailer, and a short overlay pack.

`[Map] Size` and `LocalSize` read four signed 32-bit values directly (#896).
An extra field rejects the rectangle without collecting the rest of the
list. Invalid `Size` reports an error. Missing or invalid `LocalSize` uses
`Size`.

The menu workers pass their cancellation signal to the map parser (#777, #779).
It checks before decoding each IsoMapPack5, OverlayPack and OverlayDataPack
chunk, after every 64 INI lines, and after every 4096 bytes of pack base64.
A cancelled parse returns no map. The current compressed chunk finishes
before the next check. Map packs and authored thumbnails also check
Cancel every 64 entries while collecting numbered fragments (#811).
The base64 decoder reads the sorted fragments as one stream. An individual
sort finishes before the next check. Authored thumbnails use the same
base64 interval and check again before each of their chunks. After terrain
decompression, the map parser checks Cancel every 64 records during tile
conversion and again while checking the coordinate extent (#813). The
ordinary parser uses the same format checks. Placed terrain, structure, unit,
infantry and aircraft sections also check Cancel every 64 entries during
typed conversion (#805).
Object conversion reads through optional facing and leaves the remaining
fields unused. Valid records retain their INI order.

## Authored preview

`MapPreview::parse` reads the optional `[Preview] Size=x,y,width,height` and
numbered `[PreviewPack]`. The latter uses the same chunk container with LZO1X;
the expanded bytes are row-major RGB, exactly width*height*3. The retail EB1
thumbnail is 118x61 and expands to 21,594 bytes. The native front menu uses this
source image rather than substituting a newly rendered overview.

Dimensions are limited to 1024x1024, encoded input to 8 MiB, and every chunk's
input range and total declared output are checked before decompression. Duplicate
line numbers, invalid dimensions, truncated chunks and output-size mismatches
are rejected. No preview is different from a corrupt preview. The 234-map corpus
check now validates every present authored thumbnail as well as terrain data.
The native menu uses the generated terrain image when the optional thumbnail
cannot decode (#628). Inspection and corpus validation still report the
thumbnail error. If terrain rendering also fails, the menu reports both errors.

Skirmish preview lookup follows the match loader (#642). It searches installed
assets first and accepts the explicit map path from a command-line launch.
Returning to Skirmish can use that map's thumbnail, waypoints and setup defaults.
If the file has disappeared, the preview reports its path and read error.
The Battle catalog still comes from the installed packet. Skirmish and the
loading screens show the catalog title when available and use the map filename
otherwise (#643). Preview and match lookup still use the full reference.
External map paths must resolve to regular files (#650). The shared reader
checks the opened handle and uses a nonblocking open on Unix if a path changes
during loading. A link to a regular map can still be used, and the preview
error identifies an invalid path before returning to the menu.

Native map loading limits each source to 64 MiB (#857). This budget includes
the encoded thumbnail, terrain and overlay packs, and INI rules and objects.
The asset loader checks borrowed installed entries before parsing and checks
the opened external file's length before reading. External reads remain
cancellable at 64 KiB intervals and detect data beyond the byte budget if
the file grows. The error identifies the selected source and leaves the
menu available for a corrected file. This is a native resource limit.

For EB1, 356 ore cells were projected into the authored thumbnail during the
channel-order probe. Of those, 251 samples carry gold-like RGB values and none
carry the byte-reversed gold pattern. Cells (44,31) and (45,31) both map to
(160,144,32). This supports retaining RGB for this retail preview rather than
assuming a byte order from a different game's preview description.

## Sparse simulation support

`TerrainGrid::from_tiles` distinguishes an absent coordinate from an authored
clear tile (#105, #125). The grid rectangle remains a storage/pathfinding bound;
only records resolved to valid TMP subtiles create usable cells. Ground and
flying movement, building footprints, cursor orders and session free-cell
searches reject the remaining holes. `TerrainGrid::new` still creates a fully
populated clear rectangle for synthetic scenarios. Resource/overlay edits
cannot turn absent slots into playable ground.

A map record with tile index -1 or 65535 is present clear ground. Simulation
terrain resolves it through tile set 0, as the renderer already does, retaining
the record's level and subtile. Missing/unresolved art remains unsupported
rather than becoming invented clear ground.

The retail EB1 regression enumerates all grid coordinates, checks every
traversable cell and setup entity against the authored records, checks
placement rejection at missing origins and round-trips the sparse terrain.
A separate retail-backed fixture compares a clear sentinel to explicit tile 0.
Both app terrain checks honor `OPENYR_GAMEDIR` (#594). An invalid override
fails and a configured directory without EB1.MMX fails during fixture setup.
An unset override keeps the optional standard home install.
`LocalSize` is projected radar/crop metadata, not an axis-aligned rectangle in
these map-cell coordinates. This fix preserves authored tiles outside that
crop. Blocking those additional border tiles needs controlled original-game
playable-bounds observation and is not inferred from the missing-cell defect.
Sparse support is hashed and stored in simulation save version 3; see
`docs/formats/save.md` for compatibility with older match setups.

## Bounded theater tile indexes

`TileSetIndex::parse` returns a checked `Result` (#292). A missing
`TilesInSet` means zero. A supplied count must fit an unsigned 32-bit integer
with one exception for the installed New Urban tiles (#1001).

In `URBANNMD.INI`, set 0105 names `STDMRB`, disables placement and writes a
lowercase letter `o` for the count. With the New Urban archives selected,
lookups found no `STDMRB01.UBN`, eight files for each adjacent set and four
for the set after those. Taking this one entry as empty gives 1,175 names.
Tile 949 is `PAVFXB08.UBN` and 950 is `PSHORE01.UBN`. The map renderer and
match loader then accepted Fight, downtown, GroundZe, Manhatta and RushHr.
The exception requires the extension, set number, file base, disabled
placement and exact letter to agree. Other malformed counts still fail.

Cumulative expansion is limited to 65,536 filenames and a conservative
16 MiB budget for generated filename bytes plus `String` entries. Each set is
checked before reserving or generating its names, with checked addition and
multiplication. The filename estimate uses the set's longest numeric suffix
(minimum two digits), uppercased prefix/extension and the entry size. Allocator
bookkeeping and the already-parsed INI are outside that estimate.

These are native resource limits, not established original-engine limits.
Oversized indexes and supplied malformed counts now return errors instead of
unbounded expansion or silently treating an invalid count as zero. There is
no partial index or tile-number truncation. Ordinary cumulative numbering,
retired empty sets, uppercase filenames and first-missing-section behavior
remain unchanged. Existing metadata within these bounds keeps the same names.
Map rendering, simulation terrain setup and radar propagate contextual errors;
the radar retains its existing optional-layer recovery policy.

Terrain and raster workers also check cancellation at every 256th set or generated
filename (#787). Cancellation discards the index under
construction. The same count checks and storage budgets apply to a retry.

Asset-independent tests cover huge/malformed/aggregate counts, long-prefix and
aggregate storage rejection, the 65,536-name boundary and existing numbering.
Synthetic in-memory/file assets exercise the real terrain, radar and map-render
entrypoints. A receipt-verified `mix-dump render-map` run demonstrates the
recoverable error on synthetic metadata without a PNG. This is loader/parser
verification, not a retail archive scan, complete Session, physical Mac/Retina
or original-game comparison. Simulation and save formats are unchanged.
Missing/malformed terrain templates now return contextual loader errors
([TMP recovery policy](tmp.md), #293). Coordinate-derived allocation limits
are documented below (#294).

## Declared terrain extents and native raster budgets

Map loading bounds the rectangle implied by declared terrain coordinates
before a coordinate-sized allocation (#294). `MapFile::terrain_dimensions`
checks `(maximum x + 1) * (maximum y + 1)` with checked arithmetic and limits
it to 262,144 cells, matching the resource scale of the existing 512x512
packed-entry cap. This is a native cell-budget policy, not an original-engine
coordinate maximum. Long/narrow extents within the same budget remain valid;
empty maps and sparse/unresolved subtiles retain their existing behavior.
The declared rectangle includes unresolved tile references, so hostile outliers
cannot bypass validation by failing an asset lookup. Parsed files validate it,
and terrain/radar entrypoints revalidate programmatically constructed maps.

The full RGBA terrain raster is limited to 1 GiB before optional scale-2/4
nearest-neighbor downscaling. A requested smaller output does not bypass this
native-canvas budget. Bounds and TMP-extra origins use 64-bit arithmetic;
padding, span/byte products and public 32-bit origin conversions are checked
before allocating. The downscaled allocation uses the same checked byte helper.
Ordinary geometry, margins, palette expansion and sampling are unchanged.
These limits can reject unusually large or widely separated custom maps that
previously attempted an excessive allocation. No retail-wide compatibility or
original-game limit is established while the game data is unavailable.

Match backgrounds also retain a tile index at each sampled output pixel
for exploration shading. The index image uses four bytes per output pixel
and follows the same checked dimensions and 1 GiB per-image bound as RGBA.
Its cell table is bounded by the parsed tile count. Static inspection and
map chooser renders omit those indices.

Asset-independent checks cover packed hostile coordinates, the exact cell
budget, long/narrow and zero-padding controls, programmatic terrain/radar
validation, overflowing padding and exact raster-byte arithmetic. The 1 GiB
boundary is checked without allocating at the ceiling. Actual synthetic TMPs
exercise a tiny 240x270 raster, byte-identical cancelling extreme offsets and
rejection of huge extra bounds at scales 1/2/4. The visible extra pixel, full
RGBA bytes and actual terrain setup against an independently specified sparse
Sim state hash/complete save are checked.
`OPENYR_MAP_BOUNDS_PROOF=<directory>` exports the two actual synthetic rasters
and a state receipt. This does not verify retail maps/assets, a complete
Session, native Mac/Retina input, audio or original pixel/timing parity.
Simulation and save schemas are unchanged.
