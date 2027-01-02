# VXL voxel models and HVA animations

Vehicles, aircraft and turrets are voxel models (`.vxl`) animated by matching
`.hva` files (`HTNK.VXL` + `HTNK.HVA`; turrets `HTNKTUR.VXL`, barrels
`HTNKBARL.VXL`). Parsers: `crates/yr-formats/src/vxl.rs`, `hva.rs`.

## VXL layout

```
header (802 bytes)
  char[16] "Voxel Animation\0"
  u32 palette_count     1
  u32 limb_count
  u32 tailer_count      == limb_count
  u32 body_size
  u8  remap_start       player-colour range, 16 in retail
  u8  remap_end         31 in retail
  u8  palette[768]      6-bit RGB (unused at runtime; theater palette wins)

limb header (28 bytes) x limb_count
  char[16] name         NUL-padded, e.g. "DUMMY01"
  u32 number, u32 reserved, u32 reserved

body (body_size bytes)  span tables and span data for every limb

limb tailer (92 bytes) x limb_count
  u32 span_start_ofs    body-relative: i32[x*y] column start offsets
  u32 span_end_ofs      body-relative: i32[x*y] column end offsets
  u32 span_data_ofs     body-relative: start of column data
  f32 scale             1/12 in retail
  f32 transform[12]     row-major 3x4 (rotation | translation)
  f32 min_bounds[3], max_bounds[3]
  u8  size_x, size_y, size_z
  u8  normals_mode      2 and 4 select separate direction indices per limb
```

Columns are indexed `x + y * size_x`. A start offset of `-1` means an empty
column. Otherwise, relative to `span_data_ofs`, the column is a sequence of
segments repeated until `z == size_z`:

```
u8 skip                 empty voxels before this run
u8 count
(u8 colour, u8 normal) x count
u8 count                repeated, as a check
```

The decoder validates both complete `x*y` offset tables against the body before
walking any columns. For an occupied column, the nonnegative start and inclusive
end must describe a slice inside the span data. Every segment read, including
the repeated count, stays inside that slice. Skips and voxel runs must fit the
remaining height, and reaching the top must consume the complete column.
An empty run may skip exactly to the top; it may not skip past it (#377).

An authored 2x1x4 fixture exposed the former overrun acceptance: voxels at z=1
and z=2 followed by `skip=2,count=0,count=0` ended at z=5 but parsed successfully.
The corrected parser rejects that limb. Boundary fixtures cover every larger
empty skip through 255, incomplete runs, inconsistent counts, invalid ranges,
short tables and every truncated file prefix. Separate sparse/full/empty-column
fixtures retain exact voxel coordinates, colors and normal indices. A CLI
census fixture checks the malformed model's diagnostic and failing exit while
retaining a valid exact-height neighbor.

On 2026-11-13, `mix-dump scan` over all 16 top-level retail MIX archives completed
with zero parser errors, including all 221 VXL entries. This establishes retail
compatibility for the boundary checks, not original-game rendering or timing
parity. No model, palette, animation or simulation state changes in this slice.

## HVA layout

```
char[16] name           free-form; retail holds Westwood's source path
u32 frame_count
u32 limb_count
char[16] limb_name x limb_count     matches VXL limb names by position
f32[12] transform x frame_count x limb_count   frame-major, row-major 3x4
```

The file size is exactly `24 + 16*limbs + 48*limbs*frames`. With no magic,
that identity is what `mix-dump scan` uses to recognise HVAs.

## Empirical notes (retail corpus)

- 221 VXL files, 220 HVA files. All parse, and every column's walk ends exactly on
  the byte its **end offset names: the end offset is the column's last byte**
  (the trailing duplicate count). The decoder enforces this.
- Limb counts: 213 single-limb, plus 2/3/4-limb models and one 13-limb model.
- Normals mode 2 (TS table) appears on 133 limbs, mode 4 on 113, so RA2 still
  ships TS-era voxels. Even one assembled vehicle can use both modes.
- `HTNK.VXL`: one limb `DUMMY01`, 46x34x12 grid, 4,816 voxels, scale 1/12,
  remap 16..31. `HTNK.HVA`: one frame, identity transform.
- HVA name fields leak Westwood's asset tree: `HTNK.HVA` holds
  `N:\RA2\ASSETS\C` (truncated at 16 bytes).

## Shared projection and pose measurements (#73)

`yr-render::voxels` now loads each VXL with its matching HVA, including
`TUR` and `BARL` attachments. Frame zero supplies the pose, matched by
case-insensitive limb name. Missing, malformed, unmatched or non-finite
HVA transforms fall back to the limb's VXL base transform. Invalid bounds,
zero dimensions and non-finite projected points are skipped.

Retail measurements from the installed MIX cascade on 2026-10-30:

| Part | Grid | Minimum bounds | Maximum bounds |
|---|---|---|---|
| MTNK body | 59x32x14 | -27.893934, -15.767818, 0.336604 | 30.337467, 15.979401, 13.892900 |
| MTNKTUR | 25x25x17 | -13.159321, -12.136850, 11.607287 | 11.506207, 12.298412, 28.395008 |
| MTNKBARL | 27x12x3 | 7.646459, -5.543928, 14.028087 | 33.883360, 5.728433, 16.870064 |

All three HVA poses are identity. Their boxes already place the turret
above the hull and the barrel forward of the turret. Recentering each grid
and adding guessed body-height offsets destroys those authored placements.

ROBO provides evidence for translation units. Its VXL base translation is
`(-0.064227805, 0.15023422, 0.24052116)`. Its first HVA translation is
`(-0.7707336, 1.8028107, 2.8862538)`, with a VXL scale of `0.083333336`.
Multiplying the HVA translation by that scale reproduces the base to less
than 0.00001 per axis. The renderer therefore treats HVA as a replacement
pose with scaled translation, rather than composing two copies of the
base pose. This is an inference from retail data, not a Wine parity claim.
SHAD's first rotor has HVA translation `(-421.56384, -0.7522948, 342.47903)`;
after scaling, its offset is `(-35.13032, -0.06269123, 28.53992)`.
Independent centering previously overlaid the rotor limbs on the fuselage.

The current sampling policy is
`local = min + (voxel_index + 0.5) * (max - min) / grid_size`, followed by
`rotation * local + translation`. The fixed orthographic camera uses a
45-degree azimuth and 30-degree elevation, one pixel per model unit, and
compares all parts using camera depth. It keeps the authored origin as
the ground anchor instead of normalizing every facing to 60 pixels wide.
Live canvases grow around that origin, capped at 512x512 before allocation;
the body sampling rule depends on the object type. All six sampled retail models
(MTNK, HTNK, CMIN, ROBO, SHAD, ZEP) fit without clipped body pixels at eight
facings and match the map renderer at the same ground anchor.

See the later measurements of [body coverage](#vehicle-body-coverage),
[direction indices](#vehicle-surface-directions) and [ground shadows](#vehicle-ground-shadows).
Independent turret facing remains open. No parser layout changed in this slice.

## HVA playback (#78)

Live voxel sprites now select every authored HVA frame. Each body, turret
and barrel resolves its frame independently as
`floor(absolute_sim_tick / 2) % actual_frame_count`. Missing HVA data uses
the VXL base pose. Unmatched limbs, absent transforms and non-finite
transforms fall back per limb, preserving the other parts. Static map
objects keep frame zero. Movement and firing do not restart the voxel
clock; a loaded match resumes its phase from the saved absolute tick.

The two-tick cadence at 15 ticks/s is a presentation choice, not verified
retail timing. Wine comparison remains in #6. No interpolation, turret
aiming or deployment-state selection is added to HVA playback here. Live
rendering lifts the bodies of flying units above their shadow, which stays on
the ground (#1851, #1913). That shadow is drawn without the body, because the body
no longer covers any of it (#1914). Static map backgrounds still draw map-placed
aircraft on the ground.

`yr_render::lift` turns a height in leptons into pixels for units, their shots,
clicks and brackets, with the camera that draws the models. That camera looks
down at 30 degrees, because a cell of 256 by 256 leptons becomes a diamond of
60 by 30 pixels. A lepton of height is `60 / (256 * sqrt(2)) * cos(30)` or about
0.1435 pixels, so a terrain level of 15 pixels is 104.5 leptons. ModEnc gives
208, two levels of 104, as the least useful
[JumpjetHeight](https://modenc.renegadeprojects.com/JumpjetHeight) and 207 as a
limit for [FlightLevel](https://modenc.renegadeprojects.com/FlightLevel). A
plane at `FlightLevel=1500` is drawn 215 pixels up and a hovercraft at
`HoverHeight=120` 17 pixels. Nobody has measured either in the original game.

The installed `RA2.MIX/LOCAL.MIX/SHAD.HVA` is 360 bytes: two frames and
three limbs named `CYLINDER18`, `CYLINDER09` and `DUMMY01`. In frame one,
both rotor matrices have first-row rotation values approximately
`(0.809017, 0.587785, 0)` and second-row values
`(-0.587785, 0.809017, 0)`, a 36-degree rotation from frame zero. Their
translations stay within 0.00004 source units of frame zero. The fuselage
matrix is identical in both frames. This provides an observable motion
fixture without inventing new geometry or attachment offsets.

`retail_black_hawk_rotors_animate_around_a_fixed_fuselage` checks both
poses at eight facings against separately loaded one-frame models holding
the corresponding retail transforms. Ground-aligned canvases expose
anchor drift. `OPENYR_HVA_DUMP=<external-dir>` exports these pose canvases.
MTNK, CMIN and ROBO retain one-frame art at all tested ticks. Synthetic
tests cover unequal part lengths, large clocks and malformed later poses.

`SpriteBank::get_animated_at` takes the absolute tick shared by live and
headless drawing. Its keys hold resolved per-part frames rather than
ticks. Parsed voxel models use a separate retention budget (#437), and a FIFO
caps decoded unit sprites at 8,192 entries and 128 MB, including failed
decodes. Coprime part
lengths cannot create an unbounded sprite cache or require a common loop
period. Repeated ticks, movement changes, wrapping and eviction are
checked by `retail_voxel_cache_uses_resolved_poses_and_stays_bounded`.

## Geometry-derived lighting (#82)

This was the first shared shading path. It still supplies the fallback for
unknown direction indices and RGB shading without a supported light table.
See [vehicle surface directions](#vehicle-surface-directions) for the indexed path.

When a model loads, each limb builds a sparse occupancy set from its
decoded voxels. For each voxel, the negative density gradient over the
26 neighbours supplies an outward surface normal. Neighbours at squared
grid distances 1, 2 and 3 contribute integer weights 6, 3 and 2. Symmetric
interiors therefore cancel exactly. Dividing each gradient component by
the authored cell spacing handles unequal grid dimensions. Cache storage
follows the actual decoded voxel count; it never allocates a dense volume
from a limb header. The cached normals do not change with animation ticks.

Each selected HVA/VXL pose applies its inverse transpose to the normals,
including scale, shear and reflection, without translation. The camera
then rotates them with the unit facing. The light direction in projected
camera coordinates is the normalized vector `(-0.45, -0.65, 0.61)`.
The initial #82 brightness was `0.62 + 0.38 * max(dot(normal, light), 0)`, rounded to an
8-bit multiplier and applied after palette/house remapping. Alpha, camera
depth, sampling coverage and ground anchors remain unchanged. Isolated
voxels, symmetric thin surfaces, invalid geometry and singular poses use
unlit colours rather than an arbitrary normal. These constants are artistic
choices pending the Wine comparison, not discovered format fields.

Synthetic cube tests check all six outward faces, stretched corners,
translation independence, scale/shear/reflection, fixed-light facing and
pose changes, malformed values and palette/remap shading. The retail pose
test exports MTNK, HTNK, CMIN, ROBO, SHAD and ZEP at eight facings through
`OPENYR_VOXEL_DUMP=<external-dir>`. Before/after canvases from the installed
MIX cascade on 2026-10-31 have identical alpha masks at all 48 views;
77,247 pixels receive shading. The existing retail tests also check
shared map/live pixels and ground anchors, animated rotor poses and
bounded sprite caching. Proof crops stay outside git.

## Sources

- XCC Utilities `vxl_file`/`hva_file`, ModEnc "VXL" and "HVA".
- OpenRA `VxlReader.cs`/`HvaReader.cs` (GPL-3.0), cross-check only.
- Verified against retail data as above.

## Softer unit appearance and subpixel coverage (#342)

This slice originally set the house ramp to 60-100% of the selected base
colour. It also set the provisional geometry lighting to
`0.78 + 0.22 * max(dot(normal, light), 0)` to reduce dark/light contrast.

The filtered path covers a 1.5-pixel square on a half-pixel grid. Four samples
determine coverage at each output pixel. Vehicles now use [solid body
pixels](#vehicle-body-coverage).
Unit pixels take the last covered colour in row-major order (#941). This
keeps one surface shade where adjacent materials meet. Ownerless effects
still average the covered colours. Sorting and
HVA/model transforms remain unchanged. Supersampling allocates only a visible
model footprint capped at 512x512 output pixels (four samples each), never a
supersampled terrain raster. Invalid frames and offscreen/extreme coordinates
are rejected before allocation/indexing.

The existing sprite alpha 128 marks an SHP ground shadow. Voxel half coverage
uses 127 to reserve that marker, with less than 1/255 coverage difference. Other
body coverage blends normally over the terrain; shadows still darken the ground
once. Body pixels, including black ones, cannot become accidental shadow marks.
The models retain their authored resolution and anchors; this improves sample
coverage rather than inventing geometry or blurring the whole frame.

Authored body/turret/barrel fixtures exercise 24 house/facing views, ordered
house ramps, native map/live agreement, partial coverage, depth, malformed
coordinates and bounded canvases. `OPENYR_UNIT_APPEARANCE_PROOF` with
`cargo test -p yr-render unit_appearance_projection -- --nocapture` exports an
authored atlas and geometry/coverage receipts. Retail reconstruction and original
lighting/camera/sampling comparisons require the missing install; physical
Mac/Retina verification remains open. Simulation and save fields do not change.

## Team shades from unit palettes (#532)

The six retail unit palettes (`UNITTEM`, `UNITSNO`, `UNITURB`, `UNITDES`,
`UNITLUN`, `UNITUBN`) all store a descending red ramp at indices 16 through
31. Red goes from 63 to 8 in the six-bit palette data. The previous native
ramp made the highest indices the brightest, reversing the highlights and
shadows drawn into the sprites.

Without a voxel light table, the renderer scales the house colour by
the value of the source palette entry. With the table, a vehicle uses
the [team ramp](shp.md#team-colours) after resolving its surface index.

### Indexed vehicle colours

Compare the same 848 body positions across the [ten vehicle sites](map.md#local-vehicle-light).
For each position and channel, try a constant six-bit source value,
scale by the measured light level times 0.03844, truncate and reduce
to RGB565. A single source per channel fits 767 positions across all
ten observations. The other 81 positions are Yellow markings. Those
can be explained by eight-bit channel values before lighting.

The five observed team colours are closest to entries 16, 23, 25, 26
and 27. For entry 25 the vehicle observations constrain the unlit
colour to (118, 119, 12). Adjusting the common value and saturation
coefficients to 0.4658 and 0.9641 gives (118, 119, 11) while retaining
the previous four-team office and yard measurements. At level 37 this
is one blue step too low on 32 pixels at each of two sites.

Given the closest entry, the shared ramp matches 746 of 810 team samples.
This isolates colour conversion. The renderer must also select the right
surface and lighting row. See [vehicle surface directions](#vehicle-surface-directions).

### Vehicle comparison on The Alamo

A private Blue skirmish capture gave the following results at heading 0.
At each anchor, compare only fully opaque OpenYR body pixels with the
same screen positions in the original. The mean is the absolute difference
per channel on a scale of 0 to 255.

| Model | Anchor | Exact RGB matches | Opaque pixels | Mean difference |
| --- | --- | ---: | ---: | ---: |
| MTNK | 211, 531 | 123 | 836 | 38.69 |
| AMCV | 329, 591 | 158 | 1,943 | 27.83 |

The native vehicle frames were byte-identical before and after #534.
These measurements include differences in geometry and surface lighting.
They cannot isolate rounding in the voxel house colours. See the later
[direction comparison](#vehicle-surface-directions) for Yellow vehicles.

## Unit headings on the map and in a match (#350, #881)

A unit heading runs clockwise from cell -Y in 256 steps. The model's +X
axis starts at heading 64 and the voxel camera adds 32. Both draw paths
therefore pass `(heading - 96) mod 256` to the camera. The sprite cache
keeps the heading byte alongside each part's HVA frame, house colour and local light level.
Static buildings keep their own rotation. Sprite sheets still use octants.

Rounding to a screen octant before rotating the model made a heading of 64
point down the screen at 45 degrees. A step along cell +X projects to 30
pixels right and 15 down. The direct rotation gives that 2:1 slope.

Before omitting a model from the map background, OpenYR bounds the initial
pose once, including all parts and the ground anchor. The ground diagonal of
that box bounds its width at any angle. Half the diagonal plus the projected
vertical span bounds the height. Six pixels cover the raster border and
rounding. This conservative check can leave unusually large custom art
baked into the map. Later HVA poses still have the 512 pixel per-side cap.

The asymmetric fixture in `map_facing_tests.rs` matched direct projection
and the ground anchor at 8 of 256 headings before the change and all 256
after it. A separate axis test checks the isometric projection at every
heading. The installed MTNK, HTNK, CMIN and SHAD models each gave 14
distinct samples including 255, 0 and 1. These checks cover the headings
OpenYR supplies. Original turn duration, compass conventions and individual
model front axes still need independent observations.

## Shared voxel projection setup (#434)

A decode now prepares camera sine/cosine once for the requested facing. Every
limb prepares its pose's inverse-transpose cofactors and determinant sign once;
its surface normals share that setup and the fixed light vector. These are
local values for one call, so facing changes, distinct body/turret/barrel HVA
frame counts and pose fallback cannot reuse stale state. There is no new
persistent cache, simulation field or save-format change.

The arithmetic order within each projected point and normal stays the same.
The earlier per-voxel formulas remain as an independent test oracle. All 256
headings plus three wrapped headings compare projected coordinate bits and
brightness bytes over 346 normals and eight poses, including translation,
rotation, reflection/shear, singular, extreme finite and nonfinite inputs.
Authored and six retail model checks compare distinct resolved poses at eight
facings, ownerless and two house rasters, sprite dimensions, anchors and complete
RGBA bytes. These checks cover the geometry fallback. The indexed vehicle path
has its own tests in #945.

```sh
cargo test -p yr-render shared_voxel_setup -- --nocapture
cargo test -p yr-render --release voxel_setup_scaling_probe -- --ignored --nocapture
```

The optional probe compares the earlier formulas and shared setup within one
optimized binary over identical loaded models and requests. It measures source
point projection and lighting, including the returned point vector allocation.
Model loading/normal construction, sorting, rasterization, sprite caching and
whole-frame throughput are outside the measurement. It has no CI timing limit;
results depend on the compiler and machine. Terminal proof records both paths.

## Passenger appearance (#1104)

Two private offline skirmishes showed the FV with different upper parts
after an E1 or an engineer boarded. The engineer's part stayed visible
without selection and through two changes of direction. Unloading restored
the empty appearance. The second test changed the starting infantry in a
private copy of the map.

The installed FV has `Gunner=yes` and `TurretCount=4`. Its rules pair
fields by name. The passenger's `IFVMode` matches the value of a
`*TurretWeapon` field. The matching `*TurretIndex` gives the visual
index. For example, mode 1 selects index 2 and mode 2 selects index 1.
The index is independent of the order of the names in the file.

| Passenger | Mode | Visual index | Upper part |
| --- | ---: | ---: | --- |
| Empty | | 0 | FVTUR |
| E1 or E2 | 2 | 1 | FVTUR1 |
| ENGINEER | 1 | 2 | FVTUR2 |
| GGI | 16 | 3 | FVTUR3 |

Each listed part has a VXL and a matching HVA in this installation.
Additional numbered files do not extend the declared range. The E2 and
GGI rows are rules and renderer checks. The offline observations cover
E1 and ENGINEER.

OpenYR uses the first passenger already aboard. A reservation leaves the
vehicle unchanged. The renderer applies map overrides, uses the vehicle's
image name and keeps the same ground anchor and body shadow. An unknown
mode uses the normal index. Missing or unusable numbered geometry falls
back to the ordinary parts. HTK has no such mode switch.

Run `cargo test --release -p yr-render --lib passenger_appearance` with
`OPENYR_GAMEDIR` set to check all four poses over eight headings, shared
variants, shadows and eviction. The app test uses an authored delivery van
to check the clickable silhouette, loading a save and driving with either
passenger. Independent rotation of the upper part remains unverified.

## Charge turret models (#1807)

ModEnc's [`IsChargeTurret`](https://modenc.renegadeprojects.com/IsChargeTurret)
says the object cycles its turrets before each shot and uses only `Weapon1`
and `EliteWeapon1`. [`TurretCount`](https://modenc.renegadeprojects.com/TurretCount)
says the numbered turret files are used for those systems. OpenYR draws the
cycle after a shot over the reload the simulation already holds.

The installed `SREF` has `TurretCount=4` and `IsChargeTurret=true`. The
private install has `SREF.VXL` and `SREF.HVA`, the plain `SREFTUR.VXL` and
`SREFTUR.HVA`, and numbered `SREFTUR1`, `SREFTUR2` and `SREFTUR3` with their
HVA files. It has no `SREFTUR4`, no `SREFBARL` and no numbered `SREFBARL`
file. The plain turret is 5,482 bytes and the three numbered models are
5,569, 5,809 and 6,008 bytes, so all four are distinct art. The installed
`FV` also has numbered turrets for its gunners, but it does not set
`IsChargeTurret`, so its passenger appearance is unchanged.

The renderer reads `TurretCount` from the rules section of a vehicle with
`IsChargeTurret=yes` and no `Gunner=yes`. Visual index 0 is the plain turret
drawn today, and indices 1 to `TurretCount - 1` are the numbered files, the
same index scheme the passenger gunners use. A count that is zero, negative,
missing or too large for a byte keeps the plain turret. A count of one also
keeps it, since there is no second model. A missing or broken numbered
turret file falls back to the plain turret without a gap. A numbered barrel
`BARL<n>` is used with `TUR<n>` when it exists, otherwise the plain `BARL`
goes with that turret.

Drawing uses the remaining reload `left` and a read-only reload length
`reload` from the simulation. `Sim::unit_reload` applies the unit's rank
bonus and elite weapon to the weapon it holds now. The step choices are
OpenYR choices where the pages are silent:

- With no shot yet, `left == 0`, no reload or no usable count, the plain
  ready turret shows. Older matches without a charge turret table have no
  reload, so they keep the turret they showed before.
- On the tick of the shot, `left == reload`, so the last numbered model
  shows. The step is otherwise `floor((elapsed * count) / reload)`, where
  `elapsed = reload - min(left, reload)`, and the model is the reverse
  index `count - 1 - step`. Thus a 100 tick reload with count 4 shows
  index 3 for 25 ticks, then 2, then 1, then plain for the last 25 ticks.
- When the reload does not divide by the count, integer floor division
  spreads the ticks across the slices. A 10 tick reload with count 4 shows
  index 3 for 3 ticks, then 2 for 2, then 1 for 3, then plain for 2.
- On the last tick before the next shot, `left == 1`, the plain ready
  turret shows whenever the reload is at least the count. When the reload
  is shorter than the count some steps are skipped, and a one tick reload
  stays on the shot model because the shot tick and last tick coincide.
- A save loaded half way through has no history beyond the saved cooldown
  and the current rank, so it computes the same step from those values.
- A promotion can shorten the current reload below the wait the shot had.
  The first step is then held, clamping `left` to `reload`, until the
  remaining wait fits the current reload; the cycle then runs over the
  current reload. The original game's choice for that case is unmeasured.

The model key includes the turret variant, so a charge turret keeps one
model per variant, each with the body part repeated. The picture cache
includes the variant too. For `SREF` this means three extra models and
three extra decoded pictures per facing, tilt, remap, light and pose beside
the plain one. Repeated redraws within one step reuse them; eviction and
byte limits are unchanged. Shots, beams, muzzle flashes, selection,
colour, tilt, the sidebar image and wrecks read their existing inputs. The
ground shadow comes from the same body model returned for the current
variant.

At heading 64 without tilt on this macOS host, a release build retained
226,826 bytes for the plain `SREF` model and 10,672 RGBA capacity bytes for
its 58 by 46 picture. The three extra variants added 679,602 retained model
bytes and 32,944 picture bytes. Each cold first draw took 6.6 to 7.1
milliseconds and a cached redraw took 0.9 to 1.5 microseconds. These are
single samples on a shared host.

Nothing here was compared with the original game. The files and counts
come from the private install, and the step boundaries are OpenYR choices.

## Sloped bodies and ground shadows (#1911)

What a slope and a blast do to a voxel vehicle depends on its `Locomotor`.
`IsTilter` does nothing, says
[ModEnc](https://modenc.renegadeprojects.com/IsTilter).

| Locomotor | Leans on a slope | Rocks under a blast |
| --- | --- | --- |
| Drive, Tunnel, Ship | always | always |
| Hover | never | always |
| Teleport with `Teleporter=yes`, the Chrono Miner | while it drives | while it drives |
| Teleport | never | while it drives |
| Jumpjet, Mech, Walk | never | never |

The shadow of all of them lies on the slope. A missing or unknown locomotor
counts as Teleport. Fly, DropPod and Rocket, sprites, soldiers and planes
neither lean nor rock.

The column for slopes comes from an
[older copy](https://modenc2.markjfox.net/Locomotor) of the page on
Locomotor, which says more about this than the page of today. The column for
blasts joins that copy with the page on
[Rocker](https://modenc.renegadeprojects.com/Rocker), by which every vehicle
rocks that does not fly. The copy adds that Teleport does so only while it
moves and that Mech does not at all, unless it has `Teleporter=yes`, and it
calls Walk the same as Mech. It also has Jumpjets rock while they move, and
there OpenYR follows the other page. About the Chrono Miner the pages
disagree as well. By the one on IsTilter it is level while it stands, and by
the one on [Teleporter](https://modenc.renegadeprojects.com/Teleporter) it
never leans. Nobody has checked which is right.

Turret and barrel lean after they turn, so a turret spins about the leaning
axis. Muzzle flashes, beams, trails, shells and mind control links start at
the leaning barrel, with the slope and a blast added together. A V3 missile
follows the slope only and starts up to seven pixels off while a blast rocks
its launcher. Damage smoke still rises from the ground below the vehicle,
because `DamageSmokeOffset` is not read. Selection boxes, health bars and
pips stay upright. Clicks follow the picture, so they follow the lean.

The shadow is projected onto the sloped ground with `shadow_tilt`, apart from
the lean of the body. That keeps the shadow of a hovering or a rocking
vehicle on the ground. On flat ground it is zero and the shadow is the same
as before.

One timing in a release build drew 200 tanks at 1280x720 on all twelve ramps
and on flat ground. The first frame took 31.69 ms against 7.60 ms, a frame
with all pictures cached 2.79 ms against 2.71 ms, and a frame while driving
4.87 ms against 3.43 ms.

Nothing here was compared with the original game.

## Retained unit models (#437)

Live unit model history keys each model by type and visual index.
It retains at most 128 positive or negative records
and 128 MiB of model heap capacities. FIFO hits do not refresh order; ASCII
case normalization continues to identify a type. The byte count includes the
parts vector, VXL limb vectors and names, voxel vectors, computed normal
vectors, and HVA names, limb names and frame/transform vectors, using capacities
rather than lengths. Inline palettes and HVA headers are included in the parts
allocation. Saturating sums reject an unrepresentable retained size.

On a miss, the renderer loads and draws the current model before attempting
retention. A model exceeding the byte limit is used transiently and dropped;
it is not cached as missing art. Smaller models evict the oldest retained
records until both limits fit. Decoded RGBA uses its existing independent
budget, so eviction need not discard a reusable frame. Resolved poses, anchors,
lighting, remaps, simulation and save fields are unchanged.

The limits bound retained model payload and record count, not total process
memory. Source files in AssetFs, identifier byte lengths, hash-table/deque
allocator overhead, parsing/normal-generation scratch space and projected
points remain outside the model byte count. A current oversized model can
briefly coexist with the retained budget and is reloaded on subsequent requests.

Authored tests exercise 300 valid body/turret sources and 300 malformed/missing
sources, byte eviction, negative-record accounting and oversized requests.
Complete RGBA/anchor comparisons cover eight facings, two house remaps and
four clocks including u64::MAX. With `OPENYR_GAMEDIR` set to a retail install,
the reconstruction cohort also uses a one-model retention limit across infantry
and voxel art, facings and poses. It compares complete RGBA and anchors twice.

The native app test loads a temporary EB1 map overlay with 140 aliases of six
retail voxel images. Each of four cases (640x480 and 1280x800, at two simulation
ticks) exceeds the production 128-model and 8,192-decoded-sprite history limits.
It compares complete composed frames before and after churn, then after Session
snapshot restoration. Session bytes and simulation hash, selected unit IDs and
pending commands remain identical. The temporary overlay and optional proof
images stay outside the source tree. These retail checks ran on Linux; they do
not establish original-game timing/lighting parity, physical input or macOS
presentation.

```sh
OPENYR_GAMEDIR=/path/to/RA2 cargo test -p yr-render retail_unit_byte_pressure --locked -- --nocapture
OPENYR_GAMEDIR=/path/to/RA2 cargo test -p yr-app --bin openyr retail_unit_model_eviction --locked -- --nocapture
```

When `OPENYR_GAMEDIR` is unset, both checks use the usual home-directory
installation path and skip if it is absent. An explicit path must be a directory
and provide the required retail fixtures. `OPENYR_UNIT_CACHE_PROOF` and
`OPENYR_MODEL_RETENTION_PROOF` optionally export their comparison frames.

## Retail voxel light rows

The Allied MCV resolves to `MCV.VXL`. Its yellow panels use the house
ramp and its hull uses ordinary unit colours. Multiplying RGB by a value
at or below one left the lit surfaces dark at every facing.

The 8,976-byte `VOXELS.VPL` in `RA2MD.MIX/LOCALMD.MIX` begins with
little-endian words 16, 31, 32 and a reserved word. After the 768-byte
palette are 32 rows of 256 output indices. For source index 20, rows
0, 8 and 12 give 25, 20 and 17. For hull colour 80 the same rows give
88, 80 and 15. The first example stays within the house ramp throughout.

The map and live vehicle paths look up the lit index before resolving
the theatre unit palette and house colour. For the geometry fallback,
OpenYR estimates the light direction from the normalised vector (-5, 2, 4) in camera space. For
a non-negative diffuse term d, the row is round(3 + 20d). Ambiguous
normals use row 8. Missing or unsupported tables retain RGB shading.

This fit uses a local XMP29U2 capture with DarkBlue units. Compare
opaque sprite pixels at fixed ground anchors, excluding partial edges,
shadows and terrain. At heading 0, mean absolute channel error on
a Grizzly (MTNK, image GTNK) fell from 42.90 to 38.69 across 836
pixels. On an Allied MCV it fell from 32.11 to 27.83 across 1,943.
These numbers include the [class lighting change](map.md#mobile-unit-lighting).
The same four additional Grizzly positions improved individually.
Vehicle highlights, tracks and ground shadows still differ. The light
direction and row range are estimates from this scene.

## Vehicle ground shadows

On XMP29U2, the in-game screenshot key captured the same ground before
and after moving two vehicles. The camera stayed fixed. In each crop,
count changed pixels where the new colour is the old colour divided by
two and truncated to RGB565. Reverse the comparison when the vehicle
leaves the crop. The two captures must have the same visibility and no
selection marks at the sampled positions.

Align each sprite to the reference body by maximising overlapping opaque
pixels within a few pixels of its centre. Hold that alignment fixed when
comparing shadows. The counts below record the original #943 result
with filtered vehicle bodies. They include only visible shadow pixels.
The last column counts reference shadow positions occupied by an OpenYR
body pixel, including fractional edges.

| Rules ID | Heading | Reference | OpenYR | Shared | Under body |
| --- | ---: | ---: | ---: | ---: | ---: |
| MTNK | 0 | 116 | 104 | 96 | 15 |
| MTNK | 32 | 97 | 79 | 79 | 6 |
| MTNK | 96 | 128 | 109 | 88 | 36 |
| AMCV | 0 | 385 | 271 | 267 | 70 |
| AMCV | 64 | 98 | 97 | 52 | 40 |
| Total | | 824 | 660 | 582 | 167 |

For a posed model point (x, y, z), project (x, y, 0) through the unit
camera to (u, v). The estimated ground pixel relative to the anchor is
(floor(u + z / 4) + 1, floor(v)). The lateral shift stays in screen
space as the model turns. These five poses informed the fit. They are
not independent validation. In particular, the construction vehicle at
heading 64 has a similar count but only 52 shared pixels. A one-pixel
alignment difference can change a long edge. See #973.

The renderer uses the first limb of the main image unless the art
specifies a zero-based ShadowIndex. The installed SHAD and SCHP art
specifies 2. The rules set NoShadow on types including SQD. Planes use the
same path for body and shadow (#1914), because ModEnc lists AircraftTypes for
[ShadowIndex](https://modenc.renegadeprojects.com/ShadowIndex) and the installed
rules turn the shadow off for the three missiles that fly as planes. Invalid
indices suppress the shadow. Separate attachments and ownerless effects
do not contribute. Sprite alpha 128 marks ground only. Previews with
vehicle shadows use two bits per pixel to track prior objects and vehicle
coverage. This keeps scenery-only overlaps unchanged. Both paths halve
the destination RGB channels once and preserve alpha. The native frame
keeps eight-bit channels.

## Vehicle body coverage

In an offline XMP29U2 match two standing Yellow MTNKs at the same heading
had identical RGB565 colours at all 848 body pixels. After they moved,
the exposed ground differed between the two sites at 838 positions.
That includes 135 of the 140 body pixels that touch the background along
a horizontal or vertical edge. This supports opaque body pixels. At a
third site the same outline was darker. Local light is tracked in #976.

Use the [ground comparison](#vehicle-ground-shadows) above. Changed
pixels outside the half-bright shadow form the reference body. Register
the old sprite by maximising the number of matching opaque pixels, then
keep that origin for both versions. Score each position where exactly
one mask contains a body pixel. The opaque score ignores fractional
pixels. The full score counts them as part of the outline. Neither
score includes the shadow marker.

For the five poses above, test a common offset on both axes in steps
of 1/16 pixel. Flooring projected centres gives 467 mismatches, rounding
gives 301 and flooring after adding 3/8 gives 263. That first solid-pixel rule kept
the frontmost sample per pixel in depth order. The later [sampling
change](#vehicle-surface-sampling) retains depth order and adjusts the
offset for the whole vehicle, even with shadows disabled. The projection, model origin,
canvas bounds and shadow calculation stay fixed.

The eight other headings came from a separate offline match. The counts
below compare the filtered path to solid pixels at the original alignment.

| Poses | Reference body | Opaque pixels | Fractional pixels | Opaque mismatches | Full mismatches | Shadow positions under body |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Five used for fit | 6420 | 6472 to 6467 | 549 to 0 | 332 to 263 | 675 to 263 | 167 to 41 |
| Eight reserved | 11921 | 12024 to 11973 | 808 to 0 | 569 to 556 | 1069 to 556 | 242 to 69 |

| Reserved model | Heading | Old opaque mismatches | Old fractional pixels | Old full mismatches | Solid mismatches |
| --- | ---: | ---: | ---: | ---: | ---: |
| MTNK | 128 | 64 | 87 | 125 | 66 |
| MTNK | 160 | 116 | 64 | 166 | 113 |
| MTNK | 192 | 135 | 100 | 179 | 124 |
| AMCV | 32 | 58 | 94 | 132 | 36 |
| AMCV | 96 | 15 | 72 | 77 | 18 |
| AMCV | 128 | 83 | 139 | 154 | 70 |
| AMCV | 160 | 93 | 154 | 137 | 124 |
| AMCV | 224 | 5 | 98 | 99 | 5 |

Weighting each pixel by the absolute difference in opacity gives 794.2
to 556 pixels on the reserved set. AMCV at 160 gets worse on this
measure (108.7 to 124). Searching two pixels either side of each anchor
favours a one-pixel shift left for that pose alone (124 to 72). The
renderer makes no heading-specific shift.

Across those eight poses, shared shadow pixels rise from 1087 to 1254
of 1509. Extra shadow pixels also rise from 285 to 383. AMCV at heading
128 accounts for 126 of the extras. See #977 for that projection error.

## Vehicle surface directions

For #945, group the renderer's own [surface gradients](#geometry-derived-lighting-82)
by limb mode and voxel direction index. Resolve vehicle and aircraft images
from the rules. Include turret and barrel files once each. Exclude GTNK,
MCV, HTNK and their attachments from this step. Across 107 other limbs,
sum the unit gradients, ignoring zero vectors. Require at least 256 samples,
normalise each sum and round each component to hundredths. The following
test repeats the calculation from an unmodified installation.

```sh
cargo test -p yr-render --locked --release --lib reproduce_vehicle_normal_estimates -- --ignored --nocapture
```

This gives 36 estimated directions for mode 2 (0 to 35) and 242 for mode 4
(0 to 240 and 244). Mode 4 index 255 had only 110 samples. Unknown codes
and modes retain the per-voxel gradient. These are statistical estimates.
No executable or external vector table was used.

For vehicles with a supported light table, transform each direction by
the limb pose's inverse transpose and normalise it. Rotate with the model
and camera. For camera components x, y and z, select the nearest row to
`1 - 15x + 6y + 17z`, clamped to 2 through 31. The coefficients and lower
limit were fitted on the first five views below. Cache a row only within
the current limb and pose. Model parts can differ even at the same heading.
For example, HTNK uses mode 2 for its body and turret and mode 4 for its
barrel. Missing light tables keep the previous RGB shading.

### Direction changes at fixed geometry

On XMP29U2 at (69, 24), use Gold at tick 0 and every eighth heading byte.
Change nonzero direction indices to zero and zero to one in memory.
Count changes to the lit palette index before rasterisation, then count
changed opaque pixels. The test compares each unmodified assembly with
the live sprite bank. It checks position, depth, crop, anchor, opacity and
shadow bytes independently of the colour counts.

| Model | Lit indices changed | Body pixels changed |
| --- | ---: | ---: |
| MTNK resolved to GTNK, body only | 83,280 / 144,256 | 18,303 / 24,231 |
| GTNK assembled | 98,281 / 173,984 | 19,125 / 25,957 |
| MCV assembled | 388,143 / 675,808 | 48,876 / 62,257 |
| HTNK assembled | 129,120 / 207,104 | 26,218 / 32,835 |

### Colour comparison

Reuse the [body coverage](#vehicle-body-coverage) anchors and masks.
Compare the Yellow team sprites at each cell with the private XMP29U2
captures. Truncate RGB to 5, 6 and 5 bits before scoring the common
opaque pixels. Error is the mean absolute channel difference on a 0 to
255 scale. The baseline is 285e75d. The outline and shadow bytes matched
the baseline for all 13 views.

| Views | Common pixels | Error before | Error after | Exact before | Exact after |
| --- | ---: | ---: | ---: | ---: | ---: |
| Five used for the fit | 6,312 | 38.40 | 28.99 | 1,120 | 1,702 |
| Eight other headings | 11,669 | 41.30 | 30.60 | 1,510 | 2,488 |

Error fell in each view. MTNK at heading 96 went from 40.16 to 36.00
but lost 14 exact matches (114 to 100 of 647). At the ten parked positions
on [two maps](map.md#local-vehicle-light), mean channel error fell from
43.69 to 33.12. This includes an overlapping view from the fit.

Trying every light row for the visible source index could reproduce
14,389 of 17,981 reference colours. Allowing any source index projected
to that pixel raised the count to 16,671. Some of those samples lie behind
the visible surface. This bounds the possible gain from changing sample
selection without establishing which voxel should win (#981).

## Vehicle surface sampling

On the [13 vehicle views](#colour-comparison) from #945, reversing depth
order raised mean channel error from 30.03 to 71.95. Rounding depth to
half-unit steps left the number of unreachable colours unchanged. Keep
full depth precision. The nearest sample wins each vehicle pixel. Compare
depths with `f32::total_cmp` and accept an equal depth so the later part
wins an exact tie. This gives the same result as a stable back-to-front
sort. Filtered sprites still sort before painting overlapping samples.
An authored panel rotates a quarter turn over a base and moves along the
camera ray. The base wins when the panel is behind it. The panel wins at
equal depth and in front. The test checks identical coverage at all three
poses and compares the raster with the live sprite.

### Sampling rule

Changing where a projected point lands in a pixel can change which
surfaces compete for that pixel. A fixed offset of 3/8 left repeated
errors near the ends of long bodies. Rounding the projected body centre
to the nearest pixel increased outline mismatches. The following
bounded correction is an empirical fit to the available views.

Transform the midpoint of the first body limb's bounds with its current
pose. At each eighth-turn, project that point to (x, y). The horizontal
target t is the absolute product of the camera rotation's sine and cosine,
zero on a diagonal and one half on an axis. For distance d, take the signed
remainder r from the nearest integer. Limit the correction to a quarter
pixel and taper it to zero when the neighbouring samples are equally close.

```text
r = d - round(d)
limit = min(1/4, 1 - 2 * abs(r))
adjust(d) = clamp(r, -limit, limit)
horizontal = max(0, 3/16 + adjust(t - 3/16 - x))
vertical = 1/2 + adjust(3/16 - 1/2 - y)
```

Interpolate the two offsets between adjacent eighth-turns, including
the wrap to zero. Add them just before flooring the body pixel. All
parts share the offsets. Positions, normals and shadows still use the
full heading byte. A missing or invalid first limb retains 3/8 on both
axes. Bounds and anchors are computed before sampling.

### Fixed ground anchors

Use the same Yellow XMP29U2 crops and ground positions as in #945.
For each point, try all 32 light rows on the winning source index,
then apply the team ramp, cell light and RGB565 truncation. Count a
colour as unreachable if no row matches. Separately, compare the
renderer-selected colour with the reference. Restrict both measures
to the same opaque pixels in the reference, 90c586e and the new build.
Both groups informed the choice of offset. The second group tests
additional headings, including positions where the change loses detail.

| Views | Shared pixels | Unreachable before / after | Exact before / after | Mean channel error before / after |
| --- | ---: | ---: | ---: | ---: |
| First five | 6,301 | 1,262 / 1,194 | 1,699 / 1,753 | 29.00 / 28.14 |
| Eight additional | 11,660 | 2,326 / 2,183 | 2,485 / 2,560 | 30.60 / 28.96 |
| All | 17,961 | 3,588 / 3,377 | 4,184 / 4,313 | 30.04 / 28.67 |

AMCV at heading 160 improved from 39.26 to 31.30 per channel. At
heading 32 it regressed from 28.45 to 30.87. Scoring each build against
the reference on its own common pixels gives 3,592 unreachable colours
out of 17,981 before and 3,399 out of 18,096 after.

Across all 13 masks, outline mismatches fell from 819 to 664. The
unchanged ground projection had 1,977 visible shadow matches, up from
1,960 as body coverage changed. Extra shadow pixels fell from 486 to
427 and missing pixels from 373 to 356 (#977).

### Stationary turn check

On XMP29U2, draw the Gold team at (69, 24) at tick zero with each of
the 256 headings. Record dimensions and anchors, then average the
coordinates of all opaque pixels relative to the anchor. Take the
largest Euclidean distance between successive centres, including
the step from heading 255 to 0. All 1,536 crops and anchors matched
90c586e. The largest step across the set fell from 0.510 to 0.458 pixels.
Individual peaks rose on three models. An asymmetric silhouette also
moves the centre during a turn, so these figures alone cannot establish
visible jitter (#983).

| Model | Previous peak in pixels | New peak in pixels |
| --- | ---: | ---: |
| AMCV | 0.428 | 0.339 |
| CMIN | 0.332 | 0.381 |
| FV | 0.307 | 0.289 |
| HARV | 0.419 | 0.458 |
| HTNK | 0.347 | 0.441 |
| MTNK | 0.510 | 0.409 |

### Tracking the same surface through a turn

Track a hull point by its position in the model's voxel list. Keep points
visible at all four headings on both the fixed 3/8 grid and the current
grid. At headings 223 to 226 on HTNK this left 180 points. Before rounding,
154 moved left and 26 moved right at every step. After rounding, different
groups crossed a pixel boundary at each step.

| Headings | Moved left | Stayed in column | Moved right |
| --- | ---: | ---: | ---: |
| 223 to 224 | 0 | 160 | 20 |
| 224 to 225 | 146 | 34 | 0 |
| 225 to 226 | 4 | 164 | 12 |

The mean horizontal step changed sign twice even though none of the 180
points reversed. These are OpenYR measurements at tick zero. Comparing
slow turns with independent observations remains open in #983.

## Structure turrets (#1818)

Eight structures in the installed `RULESMD.INI` set `Turret=yes` and
`TurretAnim=`. All eight set `TurretAnimIsVoxel=true` in rules and
`NewTheater=yes` in `ARTMD.INI`. None ship a damaged turret model or
theater-specific VXL files; all live in `LOCAL.MIX` or `LOCALMD.MIX` and
use the theater unit palette (`UNIT*.PAL`) with `VOXELS.VPL`.

| Type | TurretAnim | X | Y | ZAdjust | Installed VXL / HVA files | Limbs / frames | Remap voxels |
| --- | --- | ---: | ---: | ---: | --- | --- | ---: |
| `NALASR` | `LASER` | none (0) | 10 | -20 | `LASER.VXL`, `LASER.HVA` | 1 / 1 | 621 |
| `NASAM` | `SAM` | none (0) | none (0) | -20 | `SAM.VXL`, `SAM.HVA` | 1 / 1 | 590 |
| `GTGCAN` | `GTGCANTUR` | 3 | 28 | -60 | `GTGCANTUR.VXL/HVA`, `GTGCANBARL.VXL/HVA` | 1 / 1 + 1 / 1 | 2,676 + 1,033 |
| `NAFLAK` | `FLAKTUR` | 0 | 2 | -40 | `FLAKTUR.VXL`, `FLAKTUR.HVA` | 1 / 1 | 862 |
| `YAGGUN` | `YAGGUN` | 0 | 15 | -40 | `YAGGUN.VXL`, `YAGGUN.HVA` | 3 / 2 | 1,163 |
| `YAREFN` | `SMINTUR` | -25 | 15 | -50 | `SMINTUR.VXL`, `SMINTUR.HVA` | 1 / 1 | 0 |
| `CAOUTP` | `OUTP` | -30 | 14 | -140 | `OUTP.VXL`, `OUTP.HVA` | 1 / 1 | 590 |
| `CAEAST02` | `CAHEAD` | 0 | -45 | -150 | `CAHEAD.VXL`, `CAHEAD.HVA` | 1 / 1 | 0 |

`GTGCAN` is the only installed structure with a separate barrel file. Its
`TurretAnim` ends in `TUR`, and the archive holds `GTGCANBARL.VXL` and
`GTGCANBARL.HVA` with the same HVA translation as `GTGCANTUR.HVA`,
extending the gun barrel along positive X from 21.46 to 74.79 model units.
OpenYR probes `<TurretAnim>BARL`, `<TurretAnim without TUR>BARL`, and
`<Image>BARL` in order and keeps the first barrel that parses and fits the
unit sprite size cap. When none does, the turret body still draws alone.

ModEnc states that a structure needs `NewTheater=yes` or its turret is not
drawn. OpenYR follows that when it reads the rules, so drawing, map previews
and firing points agree. No installed structure tests the opposite case.

`YAGGUN.HVA` holds two frames across three limbs where frame 1 rotates the
twin barrels by 60 degrees. OpenYR draws frame 0 at rest; spinning the
barrels during fire is not wired yet. `CAEAST02` sets `Remapable=no` in
`ARTMD.INI` and `CAHEAD.VXL` and `SMINTUR.VXL` contain zero voxels in the
16..31 remap range.

### Anchor, depth and drawing policy

`TurretAnimX` and `TurretAnimY` are screen-pixel offsets from the building
SHP canvas centre (`(0, -15)` from the top-left footprint cell centre), the
same anchor used by `ActiveAnimX` and `ActiveAnimY`. Each structure turret
renders without a ground shadow (`VoxelStyle::Vehicle { shadow: None }`),
uses building cell lighting and local light posts (`ObjectLights::building`),
applies the building Force Shield additive tint, and uses
`SpriteCanvas::Projected` so its anchor stays steady at fractional zoom.
Decoded sprites sit in a bounded 8,192-entry cache keyed by turret name,
structure image, owner colour, facing, offset, light level and shield tint.

While the construction sheet plays (`BuildingAnimation::construction`),
forwards when built or backwards when packed up, the turret is hidden so it
never floats over a half-built base. A sale removes the structure at once.
Fallen debris is drawn by the destruction effect rather than the building
sprite, and placement ghosts and selection boxes use the footprint and base
dimensions. On damage, the base switches to its damaged frame while the
turret model stays intact. A positive `TurretAnimZAdjust` inserts the turret
behind the base layer; zero or negative values draw it above the base and
active overlays. `BuildingArt::idle_extent` expands by the turret offset and
model reach so a shrouded neutral structure with an overhanging turret
still clips cleanly at the shroud edge. Static map previews (`render_map`)
also draw structure turrets, at the heading the map gives the structure.

### Where shots start

Shots used to leave from the middle of the footprint. A structure whose
turret draws now fires from the turret's own origin, which
`building_turret_mount` works out from `Foundation`, `TurretAnimX` and
`TurretAnimY`. A structure whose model is missing or broken keeps firing from
the middle.

The table gives the distance in pixels from the installed `PrimaryFireFLH`
to the nearest pixel the turret draws, worst and average over 16 headings.

| Type | Foundation | Mount from the middle | From the middle, worst (average) | From the mount, worst (average) |
| --- | --- | --- | ---: | ---: |
| `NALASR` | 1x1 | 0, -5 | 0.6 (0.4) | 2.2 (1.0) |
| `NASAM` | 1x1 | 0, -15 | 9.9 (4.3) | 0.6 (0.4) |
| `GTGCAN` | 2x2 | 3, -2 | 0.5 (0.4) | 0.5 (0.4) |
| `NAFLAK` | 1x1 | 0, -13 | 4.0 (1.6) | 0.6 (0.4) |
| `YAGGUN` | 1x1 | 0, 0 | 3.2 (1.9) | 3.2 (1.9) |
| `YAREFN` | 2x2 | -25, -15 | 28.8 (21.3) | 0.8 (0.4) |
| `CAOUTP` | 4x3 | -45, -38.5 | 51.2 (39.6) | 0.5 (0.3) |

`CAEAST02` is armed but lists no firing point, so its shots start at the
mount. Five of the seven installed firing points land
within a pixel of the drawn gun at every heading, four of them only because
of the mount, which supports reading `PrimaryFireFLH` from the turret's
origin. `NALASR` is slightly worse
than before. `GTGCAN` starts its shot on the barrel but short of its end,
because `PrimaryFireFLH=250,0,230` is 41.4 model units forward and
`GTGCANBARL.VXL` reaches 74.8. The installed value is used as it is.

### Missing behaviour and unverified items

Sheet turrets (`TurretAnimIsVoxel=no`) are not supported because none of
the installed structures use them and no installed fixture establishes their
frame count or facing order. They are skipped at load time so the base
structure still draws.

The drawing leaves saves and state hashes unchanged. The heading comes from
`Sim::defence_facing`, which is 0 before the first target. In a new match the
gun [turns at `ROT`](rules.md#structure-guns-that-turn-before-they-fire)
before it fires. In an older match, and on a structure without a rate, it
jumps to the firing direction on each shot.

A turning gun is drawn at a heading between the last two ticks, along the
shorter arc, with an exact half turn clockwise as for a vehicle. While it
moves, that heading is rounded to one of 64, so a step is 5.6 degrees. The
turret of a vehicle and the hull under it do the same. A gun
at rest is drawn at its exact heading. On the tick a shot leaves, the barrel
is drawn at the firing heading at once, because the flash and the shot start
there. The flash stays at that heading while the gun goes on turning.

Each drawn heading has its own picture in the cache above. A crowd used to
push its own pictures out. In `retail_crowd_sweep_cost`, 40 guns of six kinds
and 100 tanks of eight kinds sweep over different arcs for 800 frames, on a
release build. The kept bytes are for guns and tanks.

| Kept pictures | Drawn headings | Hulls | Mean | 99th | Worst | Kept |
| ---: | ---: | --- | ---: | ---: | ---: | ---: |
| 512 | 256 | still | 21.7 ms | 26.0 ms | 28.9 ms | 3.5 + 4.3 MB |
| 8,192 | 256 | still | 1.1 ms | 22.7 ms | 29.2 ms | 9.1 + 15.9 MB |
| 8,192 | 64 | still | 0.4 ms | 6.2 ms | 16.1 ms | 2.6 + 4.3 MB |
| 8,192 | 256 | a quarter turn | 7.6 ms | 23.7 ms | 29.0 ms | 9.1 + 67.3 MB |
| 8,192 | 64 | a quarter turn | 1.7 ms | 10.3 ms | 17.3 ms | 2.6 + 37.3 MB |

The worst frames are the first ones after the art was read, when every
picture is new. The limit of 128 MB for each cache is unchanged.

The following items have not been compared against recordings of the
original game: initial rest facing before the first shot, whether idle
turrets return to a rest heading, `YAGGUN` barrel spin cadence while firing,
exact Z-buffer vs painter ordering against units and tall neighbours,
terrain-height lighting on structure models (currently only world ambient
and local light posts apply), and where the flash sits on `GTGCAN`.
