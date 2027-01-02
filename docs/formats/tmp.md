# TMP isometric terrain templates (TS/RA2)

`mix-dump render` computes inspection bounds and pixel offsets in wide signed
coordinates (#397). A small template translated to `i32::MIN` or `i32::MAX`
keeps its pixels even when its rectangle endpoint exceeds i32. The composed
RGBA raster must have supported PNG dimensions and fit a checked 1 GiB budget;
allocation failure is reported before opening the destination. Widely separated
cells or extra rectangles return an inspection error instead of wrapping bounds
or attempting unbounded allocation. Empty templates retain a transparent 1x1
image. This inspection policy changes no parser, native renderer or save format.
Authored pixel/extra/output-preservation controls pass; current retail corpus
verification needs an accessible install.

Terrain tiles: a template is a small grid of isometric diamond cells (one
file per tile set entry, e.g. `CLEAR01.TEM`, `PROAD15.URB`). The extension
selects the theater: `.TEM` temperate, `.SNO` snow, `.URB` urban, `.DES`
desert, `.LUN` lunar, `.UBN` new urban. Parser: `crates/yr-formats/src/tmp.rs`.

## Layout

```
header (16 bytes)
  u32 cells_x, cells_y      template size in cells
  u32 tile_w, tile_h        diamond size: 60x30 in RA2 (48x24 in TS)
u32 cell_offset[cells_x * cells_y]   absolute; 0 = empty cell

cell (at its offset)
  i32 x, y                  pixel position relative to template origin
  u32 extra_ofs             cell-relative: extra overlay pixels
  u32 depth_ofs             cell-relative: depth diamond
  u32 extra_depth_ofs       cell-relative: extra overlay depth
  i32 extra_x, extra_y      extra overlay rectangle, template-relative
  u32 extra_w, extra_h
  u32 flags                 1 = has extra, 2 = has depth, 4 = has damaged variant
  i8  height                elevation level
  u8  terrain_type          land class (clear, water, road, rock, ...)
  u8  ramp_type             slope shape, 0 = flat
  u8  radar_left[3], radar_right[3], pad[3]
  u8  pixels[tile_w * tile_h / 2]   colour diamond (immediately after header)
  ...depth diamond, extra pixels, extra depth at their offsets
```

The diamond is packed scanline by scanline: rows widen by 4 px per row from
4 px at the top to the full width at row `tile_h/2 - 1`, then narrow by 4. For
60x30 that is 900 bytes, and the last row has width 0. `TmpFile::diamond_rows`
returns the `(row, x_start, width)` table.

## Decoded payload budget

Each template can own up to 128 MiB of decoded colour, depth and extra
pixel data (#911). The decoder validates each range with checked
offset arithmetic and charges every layer before copying that cell.
Shared offsets remain valid within the budget. Each copy counts toward
the limit. The budget covers colour and depth diamonds for a full 64x64
template at the largest supported diamond size. Extra layers count
against the same limit.

Authored checks cover a two-cell template with shared offsets, all four
layers, the exact budget, one byte over, and the malformed-cell error for
a truncated layer. The budget applies before map, radar or inspector
rasterization. The full retail corpus was unavailable for this run.

## Empirical notes (retail corpus)

- 5,536 TMP files, all with 60x30 diamonds, parse without error.
- `ra2.mix/ISOTEMP.MIX/CLEAR01.TEM`: 1x1 cell, flat, depth present, no extra.
- `ra2.mix/ISOURB.MIX/PROAD15.URB`: 3x4 template, all 12 cells present.
- Tile-set filenames come from the theater INIs (`TEMPERATMD.INI` etc.):
  `[TileSetNNNN] FileName=clear TilesInSet=N` gives `clear01..clearNN`, with
  `a`..`g` suffixes for alternates. This recovers about 91% of TMP names.

## Sources

- XCC Utilities `tmp_ts_file`, ModEnc "TMP (TS)".
- OpenRA `TmpTSLoader.cs` (GPL-3.0), cross-check only.
- Verified against retail data as above.

## Terrain-loader recovery

Simulation terrain setup returns a filename-specific error when a referenced,
indexed template is missing or fails bounded TMP parsing (#293). It no longer
panics inside the template cache. Missing files report `terrain template
<name> is missing`; malformed files retain the parser's reason after the
filename. Successfully parsed templates are cached and reused as before.

This does not invent ground for unknown tile indexes, out-of-range subtiles or
authored empty TMP cells. Those records keep their existing sparse-grid policy.
Valid records retain TMP terrain class/ramp metadata and the map record's
height; clear-sentinel records still resolve through tile zero. No simulation
or save format changes.

Asset-independent in-memory tests cover missing, malformed and truncated TMPs,
repeated valid and clear-sentinel references, unresolved/empty subtiles, and
complete synthetic Sim save-byte/hash equivalence and roundtrip. Terminal proof
exercises the changed public `build_terrain` API directly. The separately
receipt-verified CLI smoke covers `mix-dump`, whose map-art path is distinct;
it does not establish complete Session reconstruction. Retail scans, physical
Mac/Retina, audio and original-game behavior remain unverified without data.

## Diamond geometry validation

The four-pixel row progression requires a width divisible by four and a height
of half that width (#386). Parsing accepts widths 4 through 256 with that
geometry. It rejects 2x1, 6x3 and other incompatible headers before reading cell
payloads. The former 2x1 acceptance underflowed the first row's horizontal origin
and made the release render CLI panic on a tiny authored template.

`diamond_rows` uses the same validation before allocation. Manually constructed
or modified public `TmpFile` dimensions outside this range return an empty row
table. Valid tables retain their centered first row, full-width midpoint,
zero-width final row and exactly `width * height / 2` packed pixels. TS 48x24,
RA2 60x30 and the existing 8x4 authored fixtures retain their layout. Invalid
headers now fail cleanly; no simulation or save fields change.

## Ground height during movement (#1308)

The cell level supplies the base height. Let `u` and `v` be the fractions
of a cell along increasing map x and y. Types 1 to 4 rise by `u`, `v`,
`1-u` and `1-v` levels respectively. A full level lifts an object by
15 pixels at native scale. The corners use two of these faces.

| Faces | One high corner | One low corner |
| --- | --- | --- |
| 1 and 2 | 5 | 9 |
| 3 and 2 | 6 | 10 |
| 3 and 4 | 7 | 11 |
| 1 and 4 | 8 | 12 |

The lower face gives one high corner. The higher face gives one low
corner. The shape inside a corner is an estimate. Cliffs and other
ramp codes retain the cell level. Ground picking inverts the same faces
from the frontmost possible cell. The simulation still uses the grid.

The test `retail_slope_edges_meet_on_traversable_ground` checks both ends
of each directed edge from a ramp to a neighbouring flat or supported
incline on EB1.MMX and EB2.MMX. Both cells must admit tracked vehicles.
The inferred corner heights agree on 16,808 of 16,836 edges in the local
install. The remaining 28 and the exact surface within each corner
need further measurement. The authored tests cover all 12 shapes at
scales 1, 2 and 4, a continuous ascent and a camera following a vehicle.

## Vehicle lean on slopes (#1911)

A vehicle leans with the surface that lifts it. `ground_slope_tilt` in
`crates/yr-app/src/interaction/projection.rs` takes the height half a cell to
both sides of the unit on each map axis. Over a cell edge it reads the
neighbour, provided that cell is usable ground and the two surfaces meet
there within 0.001 levels. Where they do not meet, at a cliff, a step or the
edge of the map, it looks no further than the cell edge, and no further on
the other side either. A vehicle beside a cliff therefore stays level, and a
corner ramp beside one keeps its own angle. Where two surfaces do not meet,
the lean changes at once as the vehicle crosses over. Bridges have no deck of their own
in `yr-sim` yet, so a vehicle on one follows the cell.

The rise is rounded to quarters of a full face. Flat ground, the middle of a
corner ramp (half) and a straight ramp (one) stay exact, and the steps at the
foot and the top of a ramp share a few cached pictures. One terrain level is
`LEVEL_H / cos(30 deg)` high and one cell `HALF_W * sqrt(2)` long, which
makes a straight ramp `atan(1 / sqrt(6))`, about 22.2 degrees or 99/256
radians. A corner ramp is about 16.1 degrees, 51/256 radians on each axis.
Slope and blast together are held to 127/256 radians before each axis is
rounded, which fits the two signed bytes that saves already have for a lean.

The lean follows from the shape of the ground. How the original game turns a
vehicle at the foot and the top of a ramp has not been measured.
