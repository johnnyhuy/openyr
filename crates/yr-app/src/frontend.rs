//! Retail front-menu shell. Observations and limits: formats/front-menu.md.
mod art;
mod draw;
mod message;
mod setup;
pub use art::Art;
pub use draw::{draw, Scene};
pub use message::{dialog_scroll_bounds, scroll_confirmation, scroll_message};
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
    pub map_rect: (i32, i32, i32, i32),
    pub local_rect: (i32, i32, i32, i32),
}
pub fn load_preview(directory: &str, map_name: &str, scale: u32) -> Result<Preview, String> {
    let (image, starts, map_rect, local_rect, setup) = {
        let fs =
            yr_assets::AssetFs::open(std::path::Path::new(directory)).map_err(|e| e.to_string())?;
        let bytes = fs.read(map_name).ok_or("Map is missing")?;
        let map = yr_formats::MapFile::parse(&String::from_utf8_lossy(bytes))
            .map_err(|e| e.to_string())?;
        let mut rules = yr_formats::IniFile::parse(&String::from_utf8_lossy(
            fs.read("RULESMD.INI").unwrap_or_default(),
        ));
        rules.merge_from(&map.ini);
        (
            map.preview(),
            start_points(&map.ini),
            map.size,
            map.local_size,
            crate::menu::setup::Profile::from_ini(&rules),
        )
    };
    let thumbnail_error = match image {
        Ok(Some(image)) => {
            return Ok(Preview {
                width: image.width,
                height: image.height,
                rgba: image
                    .rgb
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .flat_map(|p| [p[0], p[1], p[2], 255])
                    .collect(),
                authored: true,
                setup,
                starts,
                map_rect,
                local_rect,
            });
        }
        Ok(None) => None,
        Err(error) => Some(error),
    };
    let map = yr_render::render_map(directory, map_name, scale).map_err(|error| {
        if let Some(thumbnail_error) = thumbnail_error {
            format!("Could not render terrain: {error}. Invalid map thumbnail ({thumbnail_error})")
        } else {
            error
        }
    })?;
    Ok(Preview {
        width: map.width,
        height: map.height,
        rgba: map.rgba,
        authored: false,
        setup,
        starts,
        map_rect,
        local_rect,
    })
}

pub(crate) fn start_points(ini: &yr_formats::IniFile) -> [Option<(u16, u16)>; 8] {
    std::array::from_fn(|index| {
        let raw = ini.section("Waypoints")?.get(&index.to_string())?;
        let packed = raw.trim().parse::<u32>().ok()?;
        Some(((packed % 1000) as u16, u16::try_from(packed / 1000).ok()?))
    })
}

#[cfg(test)]
mod click_tests;
