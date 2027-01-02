//! Retail front-menu shell. Observations and limits: formats/front-menu.md.
mod art;
mod draw;
mod message;
mod options;
pub mod score;
mod setup;
pub use art::Art;
pub use draw::{draw, Scene};
pub use message::{dialog_scroll_bounds, scroll_confirmation, scroll_message};
use yr_assets::AssetFs;
use yr_formats::{IsoTile, MapFile};
#[cfg(test)]
mod tests;
#[cfg(test)]
mod warning_tests;

pub struct Preview {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub authored: bool,
    pub setup: crate::menu::setup::Profile,
    /// Raw player cells, indexed by start number rather than compacted.
    pub starts: [Option<(u16, u16)>; 8],
    pub free_for_all_starts: [bool; 8],
    pub map_rect: (i32, i32, i32, i32),
    pub local_rect: (i32, i32, i32, i32),
    /// Elevated tile centers in the generated raster, indexed by start number.
    pub generated_start_pixels: [Option<(u32, u32)>; 8],
}
// Keep at least one framebuffer sample on the thumbnail's short axis.
pub(crate) fn visible_preview_span(fitted: u64, available: u64, scale: f64) -> u64 {
    fitted.max(scale.recip().ceil() as u64).min(available)
}

pub fn load_preview(directory: &str, map_name: &str, scale: u32) -> Result<Preview, String> {
    load_preview_with_cancel(directory, map_name, scale, &|| false)
}

pub fn load_preview_with_cancel(
    directory: &str,
    map_name: &str,
    scale: u32,
    cancelled: &dyn Fn() -> bool,
) -> Result<Preview, String> {
    check_preview_cancel(cancelled)?;
    let mut fs = AssetFs::open_with_cancel(std::path::Path::new(directory), cancelled)
        .map_err(|e| e.to_string())?;
    check_preview_cancel(cancelled)?;
    let map = {
        let bytes = fs.read_map_with_cancel(map_name, cancelled)?;
        MapFile::parse_with_cancel(&String::from_utf8_lossy(&bytes), cancelled)
            .map_err(|e| e.to_string())?
    };
    preview_from_parsed_map_with_cancel(&mut fs, &map, map_name, scale, cancelled)
}

fn check_preview_cancel(cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    if cancelled() {
        Err("Preview loading cancelled".into())
    } else {
        Ok(())
    }
}

/// Build the preview from the same inputs the match renderer will use.
pub fn preview_from_parsed_map_with_cancel(
    fs: &mut AssetFs,
    map: &MapFile,
    map_name: &str,
    scale: u32,
    cancelled: &dyn Fn() -> bool,
) -> Result<Preview, String> {
    let check_cancel = || check_preview_cancel(cancelled);
    let rules = fs
        .read_ini_with_cancel("RULESMD.INI", cancelled)?
        .unwrap_or_default()
        .merge_with_cancel(&map.ini, cancelled)
        .map_err(|error| error.to_string())?;
    let starts = start_points(&map.ini);
    let free_for_all_starts = preview_free_for_all_starts(fs, map, &rules, starts, cancelled)?;
    check_cancel()?;
    let image = match map.preview_with_cancel(cancelled) {
        Err(error) if error.is_cancelled() => return Err(error.to_string()),
        image => image,
    };
    let start_tiles = if matches!(image, Ok(Some(_))) {
        [None; 8]
    } else {
        preview_start_tiles(&map.tiles, starts, &check_cancel)?
    };
    let setup = crate::menu::setup::Profile::from_ini(&rules);
    drop(rules);
    let (map_rect, local_rect) = (map.size, map.local_size);
    check_cancel()?;
    let thumbnail_error = match image {
        Ok(Some(image)) => {
            return Ok(Preview {
                width: image.width,
                height: image.height,
                rgba: preview_rgba(&image.rgb, &check_cancel)?,
                authored: true,
                setup,
                starts,
                free_for_all_starts,
                map_rect,
                local_rect,
                generated_start_pixels: [None; 8],
            });
        }
        Ok(None) => None,
        Err(error) => Some(error),
    };
    let raster = yr_render::render_parsed_map_with_cancel(
        fs,
        map,
        map_name,
        scale,
        yr_render::MapLayers::Full,
        cancelled,
    )
    .map_err(|error| {
        let cancelled = error == yr_rules::LOAD_CANCELLED
            || error == yr_assets::THEATER_MOUNT_CANCELLED
            || error == yr_formats::ini::MERGE_CANCELLED
            || error.ends_with(yr_formats::tileset::EXPANSION_CANCELLED);
        if let Some(thumbnail_error) = thumbnail_error.filter(|_| !cancelled) {
            format!("Could not render terrain: {error}. Invalid map thumbnail ({thumbnail_error})")
        } else {
            error
        }
    })?;
    let generated_start_pixels = start_tiles.map(|tile| raster.terrain_center_pixel(tile?));
    Ok(Preview {
        width: raster.width,
        height: raster.height,
        rgba: raster.rgba,
        authored: false,
        setup,
        starts,
        free_for_all_starts,
        map_rect,
        local_rect,
        generated_start_pixels,
    })
}

fn preview_start_tiles(
    tiles: &[IsoTile],
    starts: [Option<(u16, u16)>; 8],
    check_cancel: &dyn Fn() -> Result<(), String>,
) -> Result<[Option<IsoTile>; 8], String> {
    let mut result = [None; 8];
    for (slot, start) in result.iter_mut().zip(starts) {
        let Some((x, y)) = start else { continue };
        for (index, batch) in tiles.rchunks(256).enumerate() {
            if index != 0 {
                check_cancel()?;
            }
            if let Some(tile) = batch.iter().rfind(|tile| (tile.x, tile.y) == (x, y)) {
                *slot = Some(*tile);
                break;
            }
        }
    }
    Ok(result)
}

fn preview_rgba(
    rgb: &[u8],
    check_cancel: &dyn Fn() -> Result<(), String>,
) -> Result<Vec<u8>, String> {
    let (pixels, _) = rgb.as_chunks::<3>();
    let mut rgba = Vec::with_capacity(pixels.len() * 4);
    for (index, batch) in pixels.chunks(4096).enumerate() {
        if index != 0 {
            check_cancel()?;
        }
        rgba.extend(batch.iter().flat_map(|p| [p[0], p[1], p[2], 255]));
    }
    check_cancel()?;
    Ok(rgba)
}

pub(crate) fn start_points(ini: &yr_formats::IniFile) -> [Option<(u16, u16)>; 8] {
    std::array::from_fn(|index| {
        let raw = ini.section("Waypoints")?.get(&index.to_string())?;
        yr_formats::map::parse_packed_cell(raw)
    })
}

fn preview_free_for_all_starts(
    fs: &mut yr_assets::AssetFs,
    map: &yr_formats::MapFile,
    rules: &yr_formats::IniFile,
    starts: [Option<(u16, u16)>; 8],
    cancelled: &dyn Fn() -> bool,
) -> Result<[bool; 8], String> {
    if !crate::match_config::has_three_distinct_starts(starts) {
        return Ok([false; 8]);
    }
    let Some(theater) = yr_assets::Theater::from_map_name(&map.theater) else {
        return Ok([false; 8]);
    };
    if fs.theater() != Some(theater) {
        fs.set_theater_with_cancel(theater, cancelled)
            .map_err(|error| error.to_string())?;
    }
    let overlays = yr_render::type_list(rules, "OverlayTypes");
    // Keep thumbnails available even when the map's gameplay terrain cannot load.
    Ok(
        yr_render::build_terrain_with_cancel(fs, map, &overlays, theater, cancelled)
            .map(|mut grid| {
                grid.configure_land(&yr_rules::LandRules::load(rules));
                passable_start_points(starts, &grid).map(|cell| cell.is_some())
            })
            .unwrap_or([false; 8]),
    )
}

pub(crate) fn passable_start_points(
    starts: [Option<(u16, u16)>; 8],
    grid: &yr_sim::TerrainGrid,
) -> [Option<(u16, u16)>; 8] {
    starts.map(|cell| cell.filter(|&(x, y)| grid.passable(yr_sim::terrain::Loco::Track, x, y)))
}

#[cfg(test)]
mod click_tests;
