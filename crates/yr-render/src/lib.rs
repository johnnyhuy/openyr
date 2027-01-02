//! Software map renderer shared by `mix-dump render-map` (PNG) and the
//! `yr-app` window: draws a real map (terrain, overlays, buildings,
//! infantry, voxel vehicles) into an RGBA buffer through the VFS.
//!
//! Geometry: a cell (x, y) has its 60x30 diamond centred at
//! `((x - y) * 30, (x + y) * 15 - level * 15)`. Tiles are painted in
//! increasing `x + y` order; each tile's TMP "extra" overlay is placed
//! relative to that tile's diamond inside its template. Objects are
//! drawn in the same painter order. GPU sprite batching comes later;
//! this rasteriser is the correctness reference.

mod anim_clock;
mod beams;
pub use beams::{
    beam_hash, BeamStyle, LaserColor, DEFAULT_LASER_DURATION, ELECTRIC_BOLT_DURATION,
    MAX_LASER_DURATION, RAD_BEAM_AMPLITUDE_LEPTONS, RAD_BEAM_DURATION,
};
mod boundary;
pub use boundary::{
    boundary_edge, boundary_mask_pixel, boundary_sample, load_boundary_masks,
    prepare_boundary_masks, shade_toward_black, BoundaryEdge, BoundaryMasks, BoundarySample,
    BoundarySheet,
};
mod buildings;
pub mod depth;
mod effects;
pub use effects::{DamageSmokeSpec, ImpactList, SmokeProfile};
mod lighting;
pub use lighting::MapLighting;
mod colours;
pub mod png;
mod projectiles;
pub use colours::{color_add_rgb, named_color};
pub use projectiles::{LineTrail, ProjectileTrailer};
#[cfg(test)]
mod map_facing_tests;
#[cfg(test)]
#[path = "../tests/retail_support/mod.rs"]
mod retail_support;
pub mod sprites;
mod terrain_art;
pub use terrain_art::TerrainArt;
mod voxels;
pub use buildings::building_turret_mount;
pub use voxels::{firing_offset, lift, slope_rise_per_cell, tilted_firing_offset};

use std::collections::HashMap;
#[cfg(test)]
use std::fs;
use yr_assets::{AssetFs, Theater};
use yr_formats::{IniFile, MapFile, Palette, ShpFile, TileSetIndex, TmpFile};
use yr_rules::Rules;
use yr_sim::terrain::Overlay;

/// A rendered map: `width` x `height` RGBA8 pixels plus a summary line.
pub struct RenderedMap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// Last opaque terrain tile at each sampled background pixel.
    pub terrain_coverage: Option<TerrainCoverage>,
    /// World light for transient effects. The map and cached bodies are already lit.
    pub lighting: Option<Box<MapLighting>>,
    pub summary: String,
    /// Iso origin: map pixel `(0, 0)` is cell-space `(-origin_x, -origin_y)`
    /// before downscaling. Kept so the app can map sim cells <-> pixels.
    pub origin_x: i32,
    pub origin_y: i32,
    /// Downscale factor the buffer was rendered at (1, 2 or 4).
    pub scale: u32,
}

/// Terrain coverage at the final background resolution. Slot zero is padding
/// or undrawn terrain. Other slots index the cells in painter order.
pub struct TerrainCoverage {
    owners: Vec<u32>,
    cells: Vec<(u16, u16)>,
    // Include projecting tile pixels and scenery, even if overpainted later.
    bounds: Vec<[std::ops::Range<i32>; 2]>,
    /// Baked overlay or terrain-object cell at each sampled pixel. Zero means
    /// the sample is still the ground tile, or a later non-scenery bake.
    scenery: Vec<u32>,
    /// Terrain colour sampled before overlays and scenery. An unexplored
    /// object reveals this colour, with any later partial voxel coverage.
    ground: Vec<u8>,
    // A zero entry means there is no unblended diamond sample.
    ground_indices: Vec<u8>,
    ground_palette: Box<Palette>,
    tile_lights: Vec<lighting::GroundLight>,
    // Same-level flat neighbours in painter order. Ramps have no shared row.
    upper_slots: Vec<Option<[u32; 2]>>,
    /// Height of each cell, in the same order as `cells`.
    levels: Vec<u8>,
    /// Deposit-only scenery slots, separate from the ground and any drill.
    deposits: Vec<(u32, Overlay)>,
}

impl TerrainCoverage {
    fn add_cell(&mut self, cell: (u16, u16)) -> u32 {
        self.cells.push(cell);
        self.bounds.push([0..0, 0..0]);
        self.cells.len() as u32
    }

    fn include_sample(&mut self, slot: u32, x: usize, y: usize) {
        let Some(index) = slot.checked_sub(1) else {
            return;
        };
        // The raster allocation limit keeps both coordinates below i32::MAX.
        for (extent, pos) in self.bounds[index as usize]
            .iter_mut()
            .zip([x as i32, y as i32])
        {
            if extent.end == 0 || pos < extent.start {
                extent.start = pos;
            }
            extent.end = extent.end.max(pos + 1);
        }
    }

    /// Conservative column and row ranges in the same order as `cells()`.
    pub fn sample_bounds(&self) -> &[[std::ops::Range<i32>; 2]] {
        &self.bounds
    }

    pub fn owners(&self) -> &[u32] {
        &self.owners
    }

    pub fn cells(&self) -> &[(u16, u16)] {
        &self.cells
    }

    pub fn scenery(&self) -> &[u32] {
        &self.scenery
    }

    pub fn ground(&self) -> &[u8] {
        &self.ground
    }

    /// The upper left and right ground slots for a tile. Zero means there
    /// is no flat neighbour at the same height on that side.
    pub fn upper_ground_slots(&self, slot: usize) -> [u32; 2] {
        slot.checked_sub(1)
            .and_then(|i| self.upper_slots.get(i))
            .copied()
            .flatten()
            .unwrap_or_default()
    }

    /// Projecting pixels and baked scenery have their own coverage.
    pub fn is_bare_ground(&self, pixel: usize, colour: [u8; 4]) -> bool {
        self.ground_indices
            .get(pixel)
            .is_some_and(|&entry| entry != 0)
            && self.scenery[pixel] == 0
            && self.ground.as_chunks::<4>().0[pixel] == colour
    }

    /// Apply a partial shroud to the source palette on untouched terrain.
    /// Foreground artwork and projecting pixels use the composited colour.
    pub fn shrouded_ground(&self, pixel: usize, colour: [u8; 4], index: u8) -> Option<[u8; 4]> {
        let entry = *self.ground_indices.get(pixel)?;
        if entry == 0
            || !(1..127).contains(&index)
            || self.ground.as_chunks::<4>().0[pixel] != colour
        {
            return None;
        }
        let tile = (self.owners[pixel] as usize).checked_sub(1)?;
        Some(
            self.tile_lights
                .get(tile)?
                .shade(self.ground_palette.rgba(entry), index),
        )
    }

    /// Scenery slots whose resource has been exhausted in this match.
    pub fn depleted_slots<'a>(
        &'a self,
        grid: &'a yr_sim::TerrainGrid,
    ) -> impl Iterator<Item = usize> + 'a {
        self.deposits.iter().filter_map(move |&(slot, kind)| {
            let (x, y) = self.cells[slot as usize - 1];
            let cell = grid.cell(x, y)?;
            (cell.resource == 0 || cell.overlay != kind).then_some(slot as usize)
        })
    }

    pub fn levels(&self) -> &[u8] {
        &self.levels
    }
}

impl RenderedMap {
    /// Rendered-buffer pixel of cell-space point `(cell_x, cell_y)`: cell
    /// `(x, y)` spans `[x, x + 1)`, so its centre is `(x + 0.5, y + 0.5)`.
    /// Height level is ignored (flat projection).
    pub fn cell_to_px(&self, cell_x: f32, cell_y: f32) -> (f32, f32) {
        let cx = (cell_x - cell_y) * HALF_W as f32;
        let cy = (cell_x + cell_y) * HALF_H as f32;
        let s = self.scale.max(1) as f32;
        (
            (cx - self.origin_x as f32) / s,
            (cy - self.origin_y as f32) / s,
        )
    }

    /// Project an elevated tile's diamond center into the rendered raster.
    pub fn terrain_center_pixel(&self, tile: yr_formats::IsoTile) -> Option<(u32, u32)> {
        let (x, y) = cell_screen(tile.x, tile.y, tile.level);
        let scale = self.scale.max(1);
        let x = u32::try_from(i64::from(x) - i64::from(self.origin_x)).ok()? / scale;
        let y = u32::try_from(i64::from(y) + i64::from(HALF_H) - i64::from(self.origin_y)).ok()?
            / scale;
        (x < self.width && y < self.height).then_some((x, y))
    }

    /// Inverse of [`Self::cell_to_px`]: buffer pixel -> fractional cell.
    pub fn px_to_cell(&self, px: f32, py: f32) -> (f32, f32) {
        let s = self.scale.max(1) as f32;
        let cx = px * s + self.origin_x as f32;
        let cy = py * s + self.origin_y as f32;
        let a = cx / HALF_W as f32;
        let b = cy / HALF_H as f32;
        ((a + b) / 2.0, (b - a) / 2.0)
    }
}

const HALF_W: i32 = 30;
const HALF_H: i32 = 15;
pub const LEVEL_H: i32 = 15;
mod raster_bounds;

fn darken_ground(rgba: &mut [u8], pixel: usize) {
    for channel in &mut rgba[pixel * 4..pixel * 4 + 3] {
        *channel /= 2;
    }
}

fn cell_screen(x: u16, y: u16, level: u8) -> (i32, i32) {
    (
        (i32::from(x) - i32::from(y)) * HALF_W,
        (i32::from(x) + i32::from(y)) * HALF_H - i32::from(level) * LEVEL_H,
    )
}

/// Render `map_name` (a loose file in the game dir, or a path) at
/// downscale `scale` (1, 2 or 4).
pub fn render_map(gamedir: &str, map_name: &str, scale: u32) -> Result<RenderedMap, String> {
    render_map_with_cancel(gamedir, map_name, scale, MapLayers::Full, &|| false)
}

/// Match background. Reconstructable buildings and map units are drawn live
/// so animation/movement and destruction never leave baked bodies behind.
/// Inspection and chooser previews retain the complete static `render_map`.
pub fn render_map_background(
    gamedir: &str,
    map_name: &str,
    scale: u32,
) -> Result<RenderedMap, String> {
    render_map_with_cancel(
        gamedir,
        map_name,
        scale,
        MapLayers::MatchBackground,
        &|| false,
    )
}

pub enum MapLayers {
    Full,
    MatchBackground,
}

fn check_render_cancel(cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    if cancelled() {
        Err("Map rendering cancelled".into())
    } else {
        Ok(())
    }
}

fn load_tileset_index(
    fs: &AssetFs,
    theater: Theater,
    cancelled: &dyn Fn() -> bool,
) -> Result<TileSetIndex, String> {
    let (name, bytes) = theater
        .tileset_inis()
        .iter()
        .find_map(|name| fs.read(name).map(|bytes| (name, bytes)))
        .ok_or("tileset INI not found")?;
    let ini = IniFile::parse_with_cancel(&String::from_utf8_lossy(bytes), cancelled)
        .map_err(|error| error.to_string())?;
    TileSetIndex::parse_with_cancel(&ini, theater.tile_extension(), cancelled)
        .map_err(|error| format!("{name}: {error}"))
}

/// Render the selected map layers and stop at the next rendering checkpoint
/// when the caller cancels. Cancellation never returns a partial raster.
pub fn render_map_with_cancel(
    gamedir: &str,
    map_name: &str,
    scale: u32,
    layers: MapLayers,
    cancelled: &dyn Fn() -> bool,
) -> Result<RenderedMap, String> {
    if !matches!(scale, 1 | 2 | 4) {
        return Err("scale must be 1, 2 or 4".into());
    }
    let (mut vfs, map) = load_map_with_cancel(gamedir, map_name, cancelled)?;
    render_parsed_map_with_cancel(&mut vfs, &map, map_name, scale, layers, cancelled)
}

/// Load the asset catalog and parse the selected map for rendering.
pub fn load_map_with_cancel(
    gamedir: &str,
    map_name: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<(AssetFs, MapFile), String> {
    check_render_cancel(cancelled)?;
    let vfs = AssetFs::open_with_cancel(std::path::Path::new(gamedir), cancelled)
        .map_err(|e| e.to_string())?;
    check_render_cancel(cancelled)?;
    let raw = vfs.read_map_with_cancel(map_name, cancelled)?;
    let map = MapFile::parse_with_cancel(&String::from_utf8_lossy(&raw), cancelled)
        .map_err(|e| e.to_string())?;
    Ok((vfs, map))
}

/// Render with the caller's asset catalog and parsed map, mounting the map's
/// theater if needed. Cancellation never returns a partial raster.
pub fn render_parsed_map_with_cancel(
    vfs: &mut AssetFs,
    map: &MapFile,
    map_name: &str,
    scale: u32,
    layers: MapLayers,
    cancelled: &dyn Fn() -> bool,
) -> Result<RenderedMap, String> {
    if !matches!(scale, 1 | 2 | 4) {
        return Err("scale must be 1, 2 or 4".into());
    }
    check_render_cancel(cancelled)?;
    let include_map_objects = matches!(layers, MapLayers::Full);
    let theater = Theater::from_map_name(&map.theater)
        .ok_or_else(|| format!("unknown theater {}", map.theater))?;
    if vfs.theater() != Some(theater) {
        vfs.set_theater_with_cancel(theater, cancelled)
            .map_err(|error| error.to_string())?;
    }
    map.terrain_dimensions().map_err(|e| e.to_string())?;
    let index = load_tileset_index(vfs, theater, cancelled)?;
    let pal = Palette::parse(
        vfs.read(theater.palette())
            .ok_or("theater palette not found")?,
    )
    .ok_or("palette must be 768 bytes")?;
    let unit_pal = vfs
        .read(theater.unit_palette())
        .and_then(Palette::parse)
        .unwrap_or_else(|| pal.clone());
    let theater_pal = vfs
        .read(theater.theater_palette())
        .and_then(Palette::parse)
        .unwrap_or_else(|| pal.clone());

    // Game data for objects: map INI overrides merge into rules, as in game.
    let rules_ini = vfs
        .read_ini_with_cancel("RULESMD.INI", cancelled)?
        .ok_or("rulesmd.ini not found")?
        .merge_with_cancel(&map.ini, cancelled)
        .map_err(|error| error.to_string())?;
    let art_ini = vfs
        .read_ini_with_cancel("ARTMD.INI", cancelled)?
        .ok_or("artmd.ini not found")?;
    let rules = Rules::load_with_cancel(&rules_ini, &art_ini, cancelled)?;
    let houses = colours::HouseRamps::from_rules(&rules_ini);
    let mut lights = lighting::ObjectLights::for_map(map, &rules_ini, cancelled)?;
    let mut ground = lighting::GroundPalettes::new(map, &pal, &lights)?;
    let infantry = sprites::load_infantry_sequences(vfs, &rules, &art_ini, cancelled)?;
    check_render_cancel(cancelled)?;
    let live_units = if include_map_objects {
        Default::default()
    } else {
        sprites::map_unit_kinds(vfs, &rules, &infantry, map, cancelled)?
    };
    let overlay_types = type_list(&rules_ini, "OverlayTypes");

    let art = TerrainArt::load(vfs, &index, &map.tiles, cancelled)?;
    let missing = art
        .templates
        .values()
        .filter(|choices| choices.is_empty())
        .count();

    // Canvas bounds over diamonds and extras.
    let (mut x0, mut y0, mut x1, mut y1) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    let mut grow = |ax: i64, ay: i64, bx: i64, by: i64| {
        x0 = x0.min(ax);
        y0 = y0.min(ay);
        x1 = x1.max(bx);
        y1 = y1.max(by);
    };
    for t in &map.tiles {
        check_render_cancel(cancelled)?;
        let Some((_, tile)) = art.at(*t) else {
            continue;
        };
        let (cx, cy) = cell_screen(t.x, t.y, t.level);
        grow(
            i64::from(cx - HALF_W),
            i64::from(cy),
            i64::from(cx + HALF_W),
            i64::from(cy + HALF_H * 2),
        );
        if let Some(e) = &tile.extra {
            let (ox, oy) = raster_bounds::extra_origin(i64::from(cx), i64::from(cy), tile, e);
            grow(ox, oy, ox + i64::from(e.width), oy + i64::from(e.height));
        }
    }
    check_render_cancel(cancelled)?;
    let layout = raster_bounds::Layout::from_bounds(x0, y0, x1, y1)?;
    let (x0, y0, w, h) = (
        layout.origin_x,
        layout.origin_y,
        layout.width,
        layout.height,
    );
    let stride = scale as usize;
    let (ow, oh) = (w.div_ceil(stride), h.div_ceil(stride));
    let mut terrain_coverage = if !include_map_objects {
        let bytes = raster_bounds::rgba_len(ow, oh)?;
        let pixels = bytes / 4;
        let mut owners = Vec::new();
        owners
            .try_reserve_exact(pixels)
            .map_err(|e| format!("cannot allocate map tile coverage: {e}"))?;
        owners.resize(pixels, 0);
        let mut scenery = Vec::new();
        scenery
            .try_reserve_exact(pixels)
            .map_err(|e| format!("cannot allocate scenery coverage: {e}"))?;
        scenery.resize(pixels, 0);
        let mut ground = Vec::new();
        ground
            .try_reserve_exact(bytes)
            .map_err(|e| format!("cannot allocate terrain colours: {e}"))?;
        ground.resize(bytes, 0);
        let mut ground_indices = Vec::new();
        ground_indices
            .try_reserve_exact(pixels)
            .map_err(|e| format!("cannot allocate terrain palette indices: {e}"))?;
        ground_indices.resize(pixels, 0);
        Some(TerrainCoverage {
            ground_indices,
            ground_palette: Box::new(pal.clone()),
            tile_lights: Vec::with_capacity(map.tiles.len()),
            upper_slots: Vec::with_capacity(map.tiles.len()),
            owners,
            cells: Vec::with_capacity(map.tiles.len()),
            bounds: Vec::with_capacity(map.tiles.len()),
            scenery,
            ground,
            levels: Vec::with_capacity(map.tiles.len()),
            deposits: Vec::new(),
        })
    } else {
        None
    };
    check_render_cancel(cancelled)?;
    let mut rgba = vec![0u8; layout.bytes];
    for row in rgba.chunks_exact_mut(w * 4) {
        check_render_cancel(cancelled)?;
        for px in row.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    }
    let mut sorted: Vec<_> = map.tiles.iter().collect();
    sorted.sort_by_key(|t| (u32::from(t.x) + u32::from(t.y), t.x));
    let mut cell_slots: HashMap<(u16, u16), u32> = HashMap::new();
    for t in sorted {
        check_render_cancel(cancelled)?;
        let Some((tmp, tile)) = art.at(*t) else {
            continue;
        };
        let (cx, cy) = cell_screen(t.x, t.y, t.level);
        let (dx, dy) = (cx - HALF_W - x0, cy - y0);
        let (ground_palette, tile_light) = ground.for_tile(*t, cancelled)?;
        let slot = terrain_coverage.as_mut().map_or(0, |coverage| {
            // Both upper cells precede this one in painter order.
            let upper = (tile.ramp_type == 0).then(|| {
                [
                    t.x.checked_sub(1).map(|x| (x, t.y)),
                    t.y.checked_sub(1).map(|y| (t.x, y)),
                ]
                .map(|cell| {
                    cell.and_then(|cell| cell_slots.get(&cell).copied())
                        .filter(|&slot| {
                            let i = slot as usize - 1;
                            coverage.levels[i] == t.level && coverage.upper_slots[i].is_some()
                        })
                        .unwrap_or(0)
                })
            });
            coverage.upper_slots.push(upper);
            coverage.tile_lights.push(tile_light);
            let slot = coverage.add_cell((t.x, t.y));
            coverage.levels.push(t.level);
            cell_slots.insert((t.x, t.y), slot);
            slot
        });
        let mut put = |x: i64, y: i64, index: u8, diamond: bool| {
            if index == 0 || x < 0 || y < 0 || x as usize >= w || y as usize >= h {
                return;
            }
            let (x, y) = (x as usize, y as usize);
            let at = (y * w + x) * 4;
            rgba[at..at + 4].copy_from_slice(&ground_palette[usize::from(index)]);
            if let Some(coverage) = terrain_coverage
                .as_mut()
                .filter(|_| x.is_multiple_of(stride) && y.is_multiple_of(stride))
            {
                let pixel = y / stride * ow + x / stride;
                coverage.owners[pixel] = slot;
                coverage.include_sample(slot, x / stride, y / stride);
                coverage.ground_indices[pixel] = if diamond { index } else { 0 };
            }
        };
        let mut src = tile.pixels.iter();
        for &(row, xs, width) in &tmp.diamond_rows() {
            for ddx in 0..width {
                let index = *src.next().unwrap_or(&0);
                put(
                    i64::from(dx) + (xs + ddx) as i64,
                    i64::from(dy) + row as i64,
                    index,
                    true,
                );
            }
        }
        if let Some(e) = &tile.extra {
            let (ox, oy) = raster_bounds::extra_origin(i64::from(cx), i64::from(cy), tile, e);
            let (ox, oy) = (ox - i64::from(x0), oy - i64::from(y0));
            for (p, &index) in e.pixels.iter().enumerate() {
                if p.is_multiple_of(4096) {
                    check_render_cancel(cancelled)?;
                }
                put(
                    ox + (p % e.width as usize) as i64,
                    oy + (p / e.width as usize) as i64,
                    index,
                    false,
                );
            }
        }
    }
    if let Some(coverage) = terrain_coverage.as_mut() {
        for y in 0..oh {
            check_render_cancel(cancelled)?;
            for x in 0..ow {
                let src = ((y * stride) * w + x * stride) * 4;
                let dst = (y * ow + x) * 4;
                coverage.ground[dst..dst + 4].copy_from_slice(&rgba[src..src + 4]);
            }
        }
    }
    // Object passes in painter order: overlays, [Terrain] objects, placed
    // infantry/aircraft as SHPs; structures and voxel units as markers.
    let levels: HashMap<(u16, u16), u8> = map.tiles.iter().map(|t| ((t.x, t.y), t.level)).collect();
    // SHP bytes are owned here because ShpFile borrows its source data.
    let mut shps: HashMap<String, Option<Vec<u8>>> = HashMap::new();
    let mut vxl_cache: HashMap<String, Option<voxels::VoxelModel>> = HashMap::new();
    let load_shp = |vfs: &AssetFs, name: &str, shps: &mut HashMap<String, Option<Vec<u8>>>| {
        shps.entry(name.to_string())
            .or_insert_with(|| vfs.read(name).map(<[u8]>::to_vec))
            .is_some()
    };
    enum OverlayArt {
        Ordinary,
        CustomResource,
        Drill,
        Deposit(Overlay),
    }
    struct Job {
        key: u32,
        cx: i32,
        cy: i32,
        file: Option<String>,
        frame: usize,
        unit: bool,
        kind: Option<yr_rules::TechnoKind>,
        overlay: OverlayArt,
        marker: Option<[u8; 4]>,
        shadow: bool,
        remap: Option<[u8; 3]>,
        voxel: Option<(String, u16, voxels::VoxelStyle)>,
        cell: (u16, u16),
        /// Overlay or terrain object. Its pixels keep that cell for shroud.
        scenery: bool,
    }
    let mut jobs: Vec<Job> = Vec::new();
    let mut markers = 0usize;
    let cell_job = |jobs: &mut Vec<Job>,
                    x: u16,
                    y: u16,
                    file: Option<String>,
                    frame: usize,
                    unit: bool,
                    marker: Option<[u8; 4]>| {
        let level = levels.get(&(x, y)).copied().unwrap_or(0);
        let (cx, top) = cell_screen(x, y, level);
        jobs.push(Job {
            key: u32::from(x) + u32::from(y),
            cx,
            cy: top + HALF_H,
            file,
            frame,
            unit,
            kind: None,
            overlay: OverlayArt::Ordinary,
            marker,
            shadow: false,
            remap: None,
            voxel: None,
            cell: (x, y),
            scenery: false,
        });
    };
    for (i, &o) in map.overlay.iter().enumerate() {
        if i.is_multiple_of(512) {
            check_render_cancel(cancelled)?;
        }
        if o == yr_formats::map::NO_OVERLAY {
            continue;
        }
        let Some(kind) = overlay_types.get(o as usize) else {
            continue;
        };
        let x = (i % 512) as u16;
        let y = (i / 512) as u16;
        let wall = rules_ini
            .section(kind)
            .and_then(|s| s.get_bool("Wall"))
            .unwrap_or(false);
        if wall {
            let found = wall_shp_candidates(&art_ini, kind, theater)
                .into_iter()
                .find(|f| load_shp(vfs, f, &mut shps));
            if let Some(file) = found {
                if !include_map_objects {
                    continue;
                }
                let frame = usize::from(map.overlay_data[i]);
                cell_job(&mut jobs, x, y, Some(file), frame, true, None);
                let job = jobs.last_mut().unwrap();
                job.cy -= HALF_H;
                job.shadow = true;
                job.kind = Some(yr_rules::TechnoKind::Building);
                job.scenery = true;
            }
            continue;
        }
        let (image, theater_art, _) = art_image(&art_ini, kind);
        let mut file = art_file(&image, theater_art, theater);
        let resource = rules_ini
            .section(kind)
            .and_then(|s| s.get_bool("Tiberium"))
            .unwrap_or(false);
        let overlay = if !resource {
            OverlayArt::Ordinary
        } else if let Some((variant, deposit)) = deposit_variant(&image, x, y)
            .filter(|_| theater_art && image.eq_ignore_ascii_case(kind))
        {
            let alternative = art_file(&variant, true, theater);
            if load_shp(vfs, &alternative, &mut shps) {
                file = alternative;
            }
            OverlayArt::Deposit(deposit)
        } else {
            OverlayArt::CustomResource
        };
        if load_shp(vfs, &file, &mut shps) {
            let frame = usize::from(map.overlay_data[i]);
            cell_job(&mut jobs, x, y, Some(file), frame, false, None);
            let job = jobs.last_mut().unwrap();
            if matches!(overlay, OverlayArt::Deposit(_)) {
                job.cy -= 12;
            }
            job.overlay = overlay;
            job.scenery = true;
        }
    }
    for (x, y, kind) in &map.terrain {
        check_render_cancel(cancelled)?;
        let (image, theater_art, _) = art_image(&art_ini, kind);
        let file = art_file(&image, theater_art, theater);
        if load_shp(vfs, &file, &mut shps) {
            let key = u32::from(*x) + u32::from(*y);
            let ore_drill = rules_ini
                .section(kind)
                .and_then(|s| s.get_bool("SpawnsTiberium"))
                .unwrap_or(false);
            cell_job(&mut jobs, *x, *y, Some(file), 0, ore_drill, None);
            let job = jobs.last_mut().unwrap();
            if ore_drill
                && theater_art
                && image.eq_ignore_ascii_case(kind)
                && ["TIBTRE01", "TIBTRE02", "TIBTRE03"]
                    .iter()
                    .any(|id| kind.eq_ignore_ascii_case(id))
            {
                job.overlay = OverlayArt::Drill;
                job.cy -= 16;
            }
            job.shadow = true;
            job.key = key;
            job.scenery = true;
        }
    }
    let mut object = |jobs: &mut Vec<Job>,
                      obj: &yr_formats::MapObject,
                      shps: &mut HashMap<String, Option<Vec<u8>>>,
                      vfs: &AssetFs| {
        let techno = rules.techno(&obj.kind);
        let voxel = techno
            .and_then(|t| t.art.as_ref())
            .map(|a| a.voxel)
            .unwrap_or(false);
        if voxel {
            let image = techno
                .map(|t| t.image.clone())
                .unwrap_or_else(|| obj.kind.clone());
            let ok = vxl_cache
                .entry(image.to_ascii_uppercase())
                .or_insert_with(|| voxels::VoxelModel::load(vfs, &image))
                .is_some();
            if ok {
                cell_job(jobs, obj.x, obj.y, None, 0, true, None);
                let job = jobs.last_mut().unwrap();
                let facing = if techno.is_some_and(|t| t.kind == yr_rules::TechnoKind::Building) {
                    obj.facing.unwrap_or(0)
                } else {
                    voxels::unit_rotation(obj.initial_facing())
                };
                job.kind = techno.map(|t| t.kind);
                let style = techno.map_or(voxels::VoxelStyle::Filtered, |t| {
                    voxels::VoxelStyle::for_type(t, &rules_ini, &art_ini)
                });
                job.voxel = Some((image.to_ascii_uppercase(), facing, style));
                job.remap = Some(house_color(&rules_ini, &obj.owner));
                return;
            }
            markers += 1;
            cell_job(jobs, obj.x, obj.y, None, 0, true, Some([0, 200, 255, 255]));
            return;
        }
        if obj.kind.is_empty() {
            markers += 1;
            cell_job(jobs, obj.x, obj.y, None, 0, true, Some([0, 200, 255, 255]));
            return;
        }
        let image = techno
            .map(|t| t.image.clone())
            .unwrap_or_else(|| obj.kind.clone());
        let art = techno.and_then(|t| t.art.as_ref());
        let is_building = techno
            .map(|t| t.kind == yr_rules::TechnoKind::Building)
            .unwrap_or(false);
        if is_building {
            // NewTheater=yes buildings: second letter is the theater
            // letter, generic `G` variant as fallback (docs/formats/map.md).
            let candidates = building_shp_candidates(&image, theater);
            let found = candidates.iter().find(|f| load_shp(vfs, f, shps)).cloned();
            match found {
                Some(file) => {
                    let (fx, fy) = art.and_then(|a| a.foundation).unwrap_or((1, 1));
                    let level = levels.get(&(obj.x, obj.y)).copied().unwrap_or(0);
                    let (cx, top) = cell_screen(obj.x, obj.y, level);
                    let remap = Some(house_color(&rules_ini, &obj.owner));
                    let key = u32::from(obj.x) + u32::from(obj.y) + u32::from(fx) + u32::from(fy);
                    let turret_job = techno
                        .and_then(|t| t.turret.as_ref())
                        .filter(|t| t.is_voxel)
                        .and_then(|t| {
                            let tx = cx.checked_add(t.x)?;
                            let ty = top.checked_add(t.y)?;
                            let cache_key = format!(
                                "TURRET:{}:{}",
                                t.anim.to_ascii_uppercase(),
                                image.to_ascii_uppercase()
                            );
                            let ok = vxl_cache
                                .entry(cache_key.clone())
                                .or_insert_with(|| {
                                    voxels::VoxelModel::load_building_turret(vfs, &t.anim, &image)
                                })
                                .is_some();
                            ok.then(|| {
                                (
                                    t.z_adjust > 0,
                                    Job {
                                        key,
                                        cx: tx,
                                        cy: ty,
                                        file: None,
                                        frame: 0,
                                        unit: true,
                                        kind: Some(yr_rules::TechnoKind::Building),
                                        overlay: OverlayArt::Ordinary,
                                        marker: None,
                                        shadow: false,
                                        remap,
                                        voxel: Some((
                                            cache_key,
                                            voxels::unit_rotation(obj.initial_facing()),
                                            voxels::VoxelStyle::Vehicle { shadow: None },
                                        )),
                                        cell: (obj.x, obj.y),
                                        scenery: false,
                                    },
                                )
                            })
                        });
                    let base_job = Job {
                        key,
                        cx,
                        cy: top,
                        file: Some(file),
                        frame: 0,
                        unit: true,
                        kind: Some(yr_rules::TechnoKind::Building),
                        overlay: OverlayArt::Ordinary,
                        marker: None,
                        shadow: true,
                        remap,
                        voxel: None,
                        cell: (obj.x, obj.y),
                        scenery: false,
                    };
                    match turret_job {
                        Some((true, turret)) => {
                            jobs.push(turret);
                            jobs.push(base_job);
                        }
                        Some((false, turret)) => {
                            jobs.push(base_job);
                            jobs.push(turret);
                        }
                        None => jobs.push(base_job),
                    }
                }
                None => {
                    markers += 1;
                    eprintln!(
                        "no building art for {} ({})",
                        obj.kind,
                        candidates.join(", ")
                    );
                    cell_job(jobs, obj.x, obj.y, None, 0, false, Some([255, 0, 200, 255]));
                }
            }
        } else if load_shp(
            vfs,
            &art_file(&image, art.map(|a| a.theater).unwrap_or(false), theater),
            shps,
        ) {
            let file = art_file(&image, art.map(|a| a.theater).unwrap_or(false), theater);
            cell_job(jobs, obj.x, obj.y, Some(file), 0, true, None);
            let job = jobs.last_mut().unwrap();
            job.kind = techno.map(|t| t.kind);
            job.frame = sprites::standing_frame(
                infantry.get(&obj.kind.to_ascii_uppercase()),
                obj.initial_facing(),
            );
            job.shadow = true;
            job.remap = Some(house_color(&rules_ini, &obj.owner));
        } else {
            markers += 1;
            cell_job(jobs, obj.x, obj.y, None, 0, true, Some([0, 200, 255, 255]));
        }
    };
    let include_unit = |obj: &&yr_formats::MapObject| {
        include_map_objects || !live_units.contains(&obj.kind.to_ascii_uppercase())
    };
    for obj in map
        .structures
        .iter()
        .filter(|obj| !hidden_structure(&rules_ini, obj))
        .filter(|obj| {
            include_map_objects
                || live_building_art(vfs, &rules, &art_ini, &obj.kind, theater).is_none()
        })
        .chain(map.units.iter().filter(include_unit))
        .chain(map.infantry.iter().filter(include_unit))
        .chain(map.aircraft.iter().filter(include_unit))
    {
        check_render_cancel(cancelled)?;
        object(&mut jobs, obj, &mut shps, vfs);
    }
    let drawn_jobs = jobs.iter().filter(|j| j.file.is_some()).count();
    let voxel_light = voxels::light_table(vfs);
    jobs.sort_by_key(|j| j.key);
    let mut objects = voxels::VehicleCoverage::default();
    if jobs.iter().any(|j| {
        j.voxel
            .as_ref()
            .is_some_and(|(_, _, style)| style.shadow_limb().is_some())
    }) {
        objects.reserve(w * h)?;
    }
    for job in &jobs {
        check_render_cancel(cancelled)?;
        let (cx, cy) = (job.cx - x0, job.cy - y0);
        let drill_light = matches!(job.overlay, OverlayArt::Drill)
            .then(|| lighting::drill_light(&map.ini, lights.building_level(job.cell)));
        let light = match job.kind {
            Some(yr_rules::TechnoKind::Building) => {
                let level = lights.building_level(job.cell);
                lights.building(level)
            }
            Some(kind) => {
                let level = lights.vehicle_level(kind, job.cell);
                lights.at_level(kind, level)
            }
            None => lights.world.as_deref(),
        };
        if let Some((image, facing, style)) = &job.voxel {
            if let Some(Some(model)) = vxl_cache.get(image) {
                voxels::draw_voxel(
                    &mut rgba,
                    w,
                    h,
                    cx,
                    cy,
                    model,
                    *facing,
                    voxels::VoxelPaint::plain(&unit_pal, job.remap, *style).with_lighting(
                        voxel_light,
                        light,
                        &houses,
                    ),
                    |x, y, source| {
                        if job.kind == Some(yr_rules::TechnoKind::Vehicle) {
                            objects.vehicle_body(y * w + x);
                        } else {
                            objects.other_body(y * w + x);
                        }
                        let Some(coverage) = terrain_coverage.as_mut() else {
                            return;
                        };
                        if !x.is_multiple_of(stride) || !y.is_multiple_of(stride) {
                            return;
                        }
                        let pixel = y / stride * ow + x / stride;
                        if coverage.scenery[pixel] == 0 {
                            return;
                        }
                        let at = pixel * 4;
                        coverage.ground_indices[pixel] = 0;
                        voxels::blend_pixel(&mut coverage.ground[at..at + 4], source);
                        if source[3] == 255 {
                            coverage.scenery[pixel] = 0;
                        }
                    },
                );
                for [dx, dy] in model.shadow_pixels(*facing, &[], style.shadow_limb(), [0; 2]) {
                    let (x, y) = (
                        cx.saturating_add(dx) as usize,
                        cy.saturating_add(dy) as usize,
                    );
                    if x < w && y < h && objects.vehicle_shadow(y * w + x) {
                        darken_ground(&mut rgba, y * w + x);
                        if let Some(coverage) = terrain_coverage.as_mut() {
                            if x.is_multiple_of(stride) && y.is_multiple_of(stride) {
                                let pixel = y / stride * ow + x / stride;
                                coverage.ground_indices[pixel] = 0;
                                darken_ground(&mut coverage.ground, pixel);
                            }
                        }
                    }
                }
            }
            continue;
        }
        let scene_slot = if !job.scenery {
            0
        } else if let (OverlayArt::Deposit(kind), Some(coverage)) =
            (&job.overlay, terrain_coverage.as_mut())
        {
            // Sharing the ground slot would black out the entire tile on depletion.
            let slot = coverage.add_cell(job.cell);
            coverage.deposits.push((slot, *kind));
            slot
        } else if let Some(&slot) = cell_slots.get(&job.cell) {
            slot
        } else if let Some(coverage) = terrain_coverage.as_mut() {
            let slot = coverage.add_cell(job.cell);
            cell_slots.insert(job.cell, slot);
            slot
        } else {
            0
        };
        let mut mark = |x: i32, y: i32| {
            let Some(coverage) = terrain_coverage.as_mut() else {
                return;
            };
            if x < 0 || y < 0 {
                return;
            }
            let (x, y) = (x as usize, y as usize);
            if x >= w || y >= h || !x.is_multiple_of(stride) || !y.is_multiple_of(stride) {
                return;
            }
            coverage.scenery[y / stride * ow + x / stride] = scene_slot;
            coverage.include_sample(scene_slot, x / stride, y / stride);
        };
        if let Some(color) = job.marker {
            // Filled 60x30 diamond centred on the cell.
            for row in 0..30i32 {
                let width = if row < 15 {
                    4 + row * 4
                } else {
                    60 - (row - 14) * 4
                };
                for dx in 0..width.max(0) {
                    let (x, y) = (cx - width / 2 + dx, cy - HALF_H + row);
                    if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                        let at = (y as usize * w + x as usize) * 4;
                        objects.other_body(at / 4);
                        rgba[at..at + 4].copy_from_slice(&lighting::lit(light, color));
                        mark(x, y);
                    }
                }
            }
            continue;
        }
        let Some(bytes) = job
            .file
            .as_ref()
            .and_then(|f| shps.get(f))
            .and_then(Option::as_ref)
        else {
            continue;
        };
        let Ok(shp) = ShpFile::parse(bytes) else {
            continue;
        };
        let body_frames = if job.shadow {
            shp.frames.len() / 2
        } else {
            shp.frames.len()
        };
        let frame = if job.frame < body_frames {
            job.frame
        } else {
            0
        };
        let Ok(canvas) = shp.decode_frame_canvas(frame) else {
            continue;
        };
        if job.shadow && shp.frames.len() >= 2 {
            let shadow_frame = frame + shp.frames.len() / 2;
            if shadow_frame < shp.frames.len() {
                if let Ok(shadow) = shp.decode_frame_canvas(shadow_frame) {
                    let (ox, oy) = (cx - shp.width as i32 / 2, cy - shp.height as i32 / 2);
                    for (p, &index) in shadow.iter().enumerate() {
                        if p.is_multiple_of(4096) {
                            check_render_cancel(cancelled)?;
                        }
                        if index == 0 {
                            continue;
                        }
                        let (x, y) = (
                            ox + (p % shp.width as usize) as i32,
                            oy + (p / shp.width as usize) as i32,
                        );
                        if x >= 0
                            && y >= 0
                            && (x as usize) < w
                            && (y as usize) < h
                            && objects.other_shadow(y as usize * w + x as usize)
                        {
                            darken_ground(&mut rgba, y as usize * w + x as usize);
                            mark(x, y);
                        }
                    }
                }
            }
        }
        let palette = if job.unit {
            &unit_pal
        } else if matches!(
            job.overlay,
            OverlayArt::Deposit(_) | OverlayArt::CustomResource
        ) {
            &theater_pal
        } else {
            &pal
        };
        let (ox, oy) = (cx - shp.width as i32 / 2, cy - shp.height as i32 / 2);
        let light = match job.overlay {
            OverlayArt::Deposit(_) => None,
            OverlayArt::Drill => drill_light.as_ref(),
            _ => light,
        };
        let colours =
            colours::IndexedColours::new(palette, light, job.remap.map(|base| houses.shades(base)));
        for (p, &index) in canvas.iter().enumerate() {
            if p.is_multiple_of(4096) {
                check_render_cancel(cancelled)?;
            }
            if index == 0 {
                continue;
            }
            let (x, y) = (
                ox + (p % shp.width as usize) as i32,
                oy + (p / shp.width as usize) as i32,
            );
            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                let at = (y as usize * w + x as usize) * 4;
                objects.other_body(at / 4);
                let mut colour = colours.rgba(index);
                if matches!(job.overlay, OverlayArt::Deposit(_) | OverlayArt::Drill) {
                    // Native resource pixels keep the high RGB565 bits.
                    colour[0] &= 0xf8;
                    colour[1] &= 0xfc;
                    colour[2] &= 0xf8;
                }
                rgba[at..at + 4].copy_from_slice(&colour);
                mark(x, y);
            }
        }
    }

    // Optional nearest-neighbour downscale for eyeball-sized output.
    check_render_cancel(cancelled)?;
    let rgba = if stride == 1 {
        rgba
    } else {
        let mut out = vec![0u8; raster_bounds::rgba_len(ow, oh)?];
        for y in 0..oh {
            check_render_cancel(cancelled)?;
            for x in 0..ow {
                let src = ((y * stride) * w + x * stride) * 4;
                out[(y * ow + x) * 4..(y * ow + x) * 4 + 4].copy_from_slice(&rgba[src..src + 4]);
            }
        }
        out
    };
    let lighting = lights.world;
    check_render_cancel(cancelled)?;
    Ok(RenderedMap {
        width: ow as u32,
        height: oh as u32,
        rgba,
        terrain_coverage,
        lighting,
        origin_x: x0,
        origin_y: y0,
        scale,
        summary: format!(
            "{map_name} ({}, {} tiles, {} templates, {missing} missing, {drawn_jobs} object SHPs, {markers} markers, {ow}x{oh} @ scale {scale})",
            map.theater,
            map.tiles.len(),
            art.templates.len()
        ),
    })
}

fn hidden_structure(rules: &IniFile, obj: &yr_formats::MapObject) -> bool {
    rules
        .section(&obj.kind)
        .and_then(|s| s.get_bool("InvisibleInGame"))
        == Some(true)
}

pub(crate) fn live_building_art(
    vfs: &AssetFs,
    rules: &Rules,
    art_ini: &IniFile,
    kind: &str,
    theater: Theater,
) -> Option<buildings::BuildingArt> {
    let techno = rules
        .techno(kind)
        .filter(|t| t.kind == yr_rules::TechnoKind::Building)?;
    let art = techno.art.as_ref()?;
    buildings::BuildingArt::load(
        vfs,
        art_ini,
        &techno.image,
        &art.section,
        theater,
        techno.turret.as_ref(),
    )
}

/// SHP names to try for building image `image`: NewTheater art swaps the
/// second letter for the theater letter, with the generic `G` variant
/// as fallback (docs/formats/map.md), then the plain image name.
pub fn building_shp_candidates(image: &str, theater: Theater) -> Vec<String> {
    let mut candidates = Vec::new();
    if image.len() > 1 && image.is_char_boundary(1) && image.is_char_boundary(2) {
        candidates.push(format!(
            "{}{}{}.SHP",
            &image[..1],
            theater.art_letter(),
            &image[2..]
        ));
        candidates.push(format!("{}G{}.SHP", &image[..1], &image[2..]));
    }
    candidates.push(format!("{}.SHP", image.to_ascii_uppercase()));
    candidates
}

/// SHP candidates for a wall overlay: `NewTheater=yes` walls use the same
/// theater letter -> generic `G` -> plain name fallback as buildings (for
/// example `GAFWLL` resolves to `GGFWLL.SHP` outside snow).
pub fn wall_shp_candidates(art_ini: &IniFile, kind: &str, theater: Theater) -> Vec<String> {
    let (image, theater_art, new_theater) = art_image(art_ini, kind);
    if new_theater {
        building_shp_candidates(&image, theater)
    } else {
        vec![art_file(&image, theater_art, theater)]
    }
}

/// Voxel palette colour of `index`, with the house remap range (16..=31)
/// tinted by `remap` at the source entry's brightness.
pub(crate) fn remap_rgba(pal: &Palette, index: u8, remap: Option<[u8; 3]>) -> [u8; 4] {
    let source = pal.rgba(index);
    match (remap, index) {
        (Some(base), 16..=31) => {
            // Retail unit palettes put the brightest red at 16 and the darkest at 31.
            let level = u16::from(source[0].max(source[1]).max(source[2]));
            let c = |v: u8| ((u16::from(v) * level + 127) / 255) as u8;
            [c(base[0]), c(base[1]), c(base[2]), 255]
        }
        _ => source,
    }
}

/// Ordered values of a `rulesmd.ini` type-list section (`0=FOO`, `1=BAR`).
pub fn type_list(ini: &IniFile, section: &str) -> Vec<String> {
    let Some(sec) = ini.section(section) else {
        return Vec::new();
    };
    let mut entries: Vec<(u32, String)> = sec
        .entries
        .iter()
        .filter_map(|(k, v)| {
            let n: u32 = k.trim().parse().ok()?;
            let name = v.split(';').next()?.split(',').next()?.trim().to_string();
            (!name.is_empty()).then_some((n, name))
        })
        .collect();
    entries.sort_by_key(|e| e.0);
    entries.into_iter().map(|e| e.1).collect()
}

/// `(image, theater-extension, new-theater)` for a type: `Image=` in
/// its artmd section, defaulting to the type ID.
fn art_image(art: &IniFile, kind: &str) -> (String, bool, bool) {
    let sec = art.section(kind);
    let image = sec
        .and_then(|s| s.get("Image"))
        .map(|v| v.split(';').next().unwrap_or(v).trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| kind.to_string());
    let flag = |k: &str| sec.map(|s| s.get_bool(k).unwrap_or(false)).unwrap_or(false);
    (image, flag("Theater"), flag("NewTheater"))
}

// Flat resource fields name the first member of a twelve-image family.
// Keep explicit images and other overlay families as authored.
fn deposit_variant(image: &str, x: u16, y: u16) -> Option<(String, Overlay)> {
    let (prefix, kind) = if image.eq_ignore_ascii_case("TIB01") {
        ("TIB", Overlay::Ore)
    } else if image.eq_ignore_ascii_case("GEM01") {
        ("GEM", Overlay::Gem)
    } else {
        return None;
    };
    let number = 1 + u32::from(x) * u32::from(y) % 12;
    Some((format!("{prefix}{number:02}"), kind))
}

fn art_file(image: &str, theater_art: bool, theater: Theater) -> String {
    if theater_art {
        format!(
            "{}.{}",
            image.to_ascii_uppercase(),
            theater.tile_extension()
        )
    } else {
        format!("{}.SHP", image.to_ascii_uppercase())
    }
}

/// Owner house colour as RGB: the owner's `Color=` name resolved through
/// the `[Colors]` HSV table in rules. Neutral grey when unknown.
pub fn house_color(rules: &IniFile, owner: &str) -> [u8; 3] {
    let name = rules
        .section(owner)
        .and_then(|s| s.get("Color"))
        .map(|v| v.split(';').next().unwrap_or(v).trim().to_string())
        .unwrap_or_else(|| "LightGrey".to_string());
    named_color(rules, &name)
}

/// Build the sim terrain grid for a parsed map: TMP terrain types and
/// ramps per cell, resource bails on ore/gem overlay cells, walls from
/// wall/fence/sandbag overlays. Grid spans the tile extents (iso
/// coordinates run past `Size=`; see docs/formats/map.md).
pub fn build_terrain(
    fs: &mut yr_assets::AssetFs,
    map: &MapFile,
    overlay_types: &[String],
    theater: yr_assets::Theater,
) -> Result<yr_sim::TerrainGrid, String> {
    build_terrain_with_cancel(fs, map, overlay_types, theater, &|| false)
}

/// Build gameplay terrain with cancellation checks between tile and overlay batches.
pub fn build_terrain_with_cancel(
    fs: &mut yr_assets::AssetFs,
    map: &MapFile,
    overlay_types: &[String],
    theater: yr_assets::Theater,
    cancelled: &dyn Fn() -> bool,
) -> Result<yr_sim::TerrainGrid, String> {
    check_render_cancel(cancelled)?;
    map.terrain_dimensions().map_err(|e| e.to_string())?;
    let index = load_tileset_index(fs, theater, cancelled)?;
    let mut tmps: std::collections::HashMap<String, TmpFile> = std::collections::HashMap::new();
    let mut rows: Vec<(u16, u16, u8, u8, u8)> = Vec::new();
    for (i, t) in map.tiles.iter().enumerate() {
        if i % 256 == 0 {
            check_render_cancel(cancelled)?;
        }
        let id = t.tile.unwrap_or(0);
        let Some(name) = index.file_for(id) else {
            continue;
        };
        let tmp = match tmps.entry(name.to_string()) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let bytes = fs
                    .read(name)
                    .ok_or_else(|| format!("terrain template {name} is missing"))?;
                let template = TmpFile::parse(bytes)
                    .map_err(|error| format!("terrain template {name}: {error}"))?;
                entry.insert(template)
            }
        };
        if let Some(cell) = tmp.tiles.get(t.subtile as usize).and_then(Option::as_ref) {
            rows.push((t.x, t.y, t.level, cell.terrain_type, cell.ramp_type));
        }
    }
    let (w, h) = rows.iter().fold((0usize, 0usize), |(w, h), r| {
        (w.max(r.0 as usize + 1), h.max(r.1 as usize + 1))
    });
    let mut grid = yr_sim::TerrainGrid::from_tiles(0, 0, w, h, rows.into_iter());
    // Overlay type indices follow the rules [OverlayTypes] order.
    for (i, &o) in map.overlay.iter().enumerate() {
        if i % 256 == 0 {
            check_render_cancel(cancelled)?;
        }
        if o == yr_formats::map::NO_OVERLAY {
            continue;
        }
        let Some(kind) = overlay_types.get(o as usize) else {
            continue;
        };
        let (x, y) = ((i % 512) as u16, (i / 512) as u16);
        let upper = kind.to_ascii_uppercase();
        if upper.contains("TIB") || upper.starts_with("GEM") {
            let bails = 2 + (map.overlay_data[i] % 5);
            let gem = upper.starts_with("GEM");
            grid.set_resource(
                x,
                y,
                if gem {
                    yr_sim::terrain::Overlay::Gem
                } else {
                    yr_sim::terrain::Overlay::Ore
                },
                bails,
            );
        } else if ["WALL", "FENCE", "SAND", "BARB", "CYCL"]
            .iter()
            .any(|k| upper.contains(k))
        {
            grid.set_overlay(x, y, yr_sim::terrain::Overlay::Wall);
        }
    }
    check_render_cancel(cancelled)?;
    Ok(grid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voxel_house_tint_uses_the_source_palette_shades() {
        let mut palette = Palette::parse(&[17; 768]).unwrap();
        palette.entries[16] = (63, 0, 0);
        palette.entries[23] = (0, 0, 41);
        palette.entries[31] = (0, 8, 0);
        let gold = [252, 255, 16];
        let blue = [34, 111, 212];
        assert_eq!(remap_rgba(&palette, 16, Some(gold)), [252, 255, 16, 255]);
        assert_eq!(remap_rgba(&palette, 23, Some(gold)), [164, 166, 10, 255]);
        assert_eq!(remap_rgba(&palette, 31, Some(gold)), [32, 32, 2, 255]);
        assert_eq!(remap_rgba(&palette, 16, Some(blue)), [34, 111, 212, 255]);
        assert_eq!(remap_rgba(&palette, 31, Some(blue)), [4, 14, 27, 255]);
        assert_eq!(remap_rgba(&palette, 31, None), palette.rgba(31));
        assert_eq!(remap_rgba(&palette, 32, Some(gold)), palette.rgba(32));
    }

    #[test]
    fn terrain_centers_use_the_raster_origin_scale_and_tile_height() {
        let map = RenderedMap {
            width: 100,
            height: 100,
            rgba: Vec::new(),
            terrain_coverage: None,
            lighting: None,
            summary: String::new(),
            origin_x: -90,
            origin_y: 50,
            scale: 2,
        };
        let mut tile = yr_formats::IsoTile {
            x: 4,
            y: 5,
            tile: None,
            subtile: 0,
            level: 3,
        };
        assert_eq!(map.terrain_center_pixel(tile), Some((30, 27)));
        tile.level = 0;
        assert_eq!(map.terrain_center_pixel(tile), Some((30, 50)));
        tile.y = 8;
        assert_eq!(map.terrain_center_pixel(tile), None);
    }

    #[test]
    fn cell_px_round_trip() {
        // Arrange
        let map = RenderedMap {
            width: 10,
            height: 10,
            rgba: vec![0; 400],
            terrain_coverage: None,
            lighting: None,
            summary: String::new(),
            origin_x: -90,
            origin_y: -200,
            scale: 2,
        };
        // Act / Assert
        for (x, y) in [(0.0f32, 0.0f32), (10.5, 3.25), (40.0, 40.0)] {
            let (px, py) = map.cell_to_px(x, y);
            let (rx, ry) = map.px_to_cell(px, py);
            assert!(
                (rx - x).abs() < 0.001 && (ry - y).abs() < 0.001,
                "({x},{y}) -> ({px},{py}) -> ({rx},{ry})"
            );
        }
    }

    #[test]
    fn wall_shp_candidates_follow_new_theater_fallback() {
        let art = IniFile::parse(
            "[GAWALL]\nNewTheater=yes\n\
             [GAFWLL]\nNewTheater=yes\n\
             [PLAIN]\nImage=CUSTOM\n",
        );
        assert_eq!(
            wall_shp_candidates(&art, "GAWALL", Theater::Temperate),
            ["GTWALL.SHP", "GGWALL.SHP", "GAWALL.SHP"]
        );
        assert_eq!(
            wall_shp_candidates(&art, "GAFWLL", Theater::Temperate),
            ["GTFWLL.SHP", "GGFWLL.SHP", "GAFWLL.SHP"]
        );
        assert_eq!(
            wall_shp_candidates(&art, "GAFWLL", Theater::Snow),
            ["GAFWLL.SHP", "GGFWLL.SHP", "GAFWLL.SHP"]
        );
        assert_eq!(
            wall_shp_candidates(&art, "PLAIN", Theater::Urban),
            ["CUSTOM.SHP"]
        );
    }
}

#[cfg(test)]
mod named_color_tests {
    use super::*;
    #[test]
    fn exact_hsv_components_do_not_cross_a_presentation_quantum() {
        let rules = IniFile::parse("[Colors]\nSovietLoad=0,235,255\nAlliedLoad=164,255,255\nGrey=0,0,128\nWrap=255,255,255\nBad=0,256,255\nExtra=0,255,255,0\nNegative=-1,255,255\n");
        assert_eq!(named_color(&rules, "SovietLoad"), [255, 20, 20]);
        assert_eq!(named_color(&rules, "AlliedLoad"), [0, 36, 255]);
        assert_eq!(named_color(&rules, "Grey"), [128; 3]);
        assert_eq!(named_color(&rules, "Wrap"), [255, 0, 0]);
        for name in ["Bad", "Extra", "Negative", "Missing"] {
            assert_eq!(named_color(&rules, name), [170; 3]);
        }
    }
}

#[cfg(test)]
mod tileset_loading_tests;

#[cfg(test)]
mod tmp_loading_tests;

#[cfg(test)]
mod map_extent_tests;
