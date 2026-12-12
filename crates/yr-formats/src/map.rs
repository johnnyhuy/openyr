//! RA2/YR map files (`.map`/`.mpr`/`.yrm`): an INI with packed binary
//! sections. Spec with evidence: `docs/formats/map.md`.

use crate::compress::{
    base64_decode_fragments, lcw_decompress, lzo1x_decompress, unpack_chunks_with_cancel,
    DecompressError,
};
use crate::ini::{IniFile, IniSection, PARSE_CANCEL_LINES};

/// Overlay and overlay-data packs cover a fixed 512x512 cell grid.
pub const OVERLAY_GRID: usize = 512;
/// Native resource budget, not an original-engine coordinate limit.
pub const MAX_TERRAIN_CELLS: usize = OVERLAY_GRID * OVERLAY_GRID;
const ISO_ENTRY_BYTES: usize = 11;
const ISO_TRAILER_BYTES: usize = 4;
const MAX_ISO_PACK_BYTES: usize = ISO_ENTRY_BYTES * MAX_TERRAIN_CELLS + ISO_TRAILER_BYTES;
/// No overlay in this cell.
pub const NO_OVERLAY: u8 = 0xFF;

/// Decode a packed terrain or waypoint cell, stored as y * 1000 + x.
pub fn parse_packed_cell(value: &str) -> Option<(u16, u16)> {
    let packed = value.trim().parse::<u32>().ok()?;
    Some(((packed % 1000) as u16, u16::try_from(packed / 1000).ok()?))
}

/// One cell from `[IsoMapPack5]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsoTile {
    pub x: u16,
    pub y: u16,
    /// Global tile index across the theater's tile sets; `None` = clear.
    pub tile: Option<u32>,
    /// Cell within the TMP template.
    pub subtile: u8,
    /// Height level.
    pub level: u8,
}

/// A placed object line from `[Structures]`, `[Units]`, `[Infantry]` or
/// `[Aircraft]` (`owner,type,health,x,y,...`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapObject {
    pub owner: String,
    pub kind: String,
    pub health: u16,
    pub x: u16,
    pub y: u16,
    /// Facing (0-255) where the line carries one.
    pub facing: Option<u16>,
}

impl MapObject {
    /// Native setup policy: missing/malformed facing is zero, values above
    /// the authored byte range saturate at 255. Keep the parsed value for tools.
    pub fn initial_facing(&self) -> u8 {
        self.facing.unwrap_or(0).min(255) as u8
    }
}

#[derive(Debug)]
pub enum MapError {
    Cancelled,
    MissingSection(&'static str),
    BadValue(&'static str),
    TerrainExtent,
    Pack(&'static str, DecompressError),
}

impl std::fmt::Display for MapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MapError::Cancelled => write!(f, "map parsing cancelled"),
            MapError::MissingSection(s) => write!(f, "map has no [{s}]"),
            MapError::BadValue(k) => write!(f, "map has an invalid {k}"),
            MapError::TerrainExtent => {
                write!(f, "map terrain coordinate extent exceeds 262144 cells")
            }
            MapError::Pack(s, e) => write!(f, "[{s}]: {e}"),
        }
    }
}

impl std::error::Error for MapError {}

impl MapError {
    /// Cancellation while reading map text, converting records or decoding a pack.
    pub fn is_cancelled(&self) -> bool {
        matches!(
            self,
            MapError::Cancelled | MapError::Pack(_, DecompressError::Cancelled)
        )
    }
}

#[derive(Debug, Clone)]
pub struct MapFile {
    /// `[Map] Theater=` (e.g. `TEMPERATE`).
    pub theater: String,
    /// `[Map] Size=` as `(x, y, width, height)`.
    pub size: (i32, i32, i32, i32),
    /// `[Map] LocalSize=`: the playable area.
    pub local_size: (i32, i32, i32, i32),
    pub tiles: Vec<IsoTile>,
    /// Overlay type index per cell (`x + y * 512`), or [`NO_OVERLAY`].
    pub overlay: Vec<u8>,
    /// Overlay frame/data byte per cell.
    pub overlay_data: Vec<u8>,
    /// `[Terrain]`: cell -> terrain type (trees, etc.).
    pub terrain: Vec<(u16, u16, String)>,
    pub structures: Vec<MapObject>,
    pub units: Vec<MapObject>,
    pub infantry: Vec<MapObject>,
    pub aircraft: Vec<MapObject>,
    /// The full INI, for sections not modelled here (rules overrides, etc.).
    pub ini: IniFile,
}

fn terrain_dimensions(
    tiles: &[IsoTile],
    cancelled: &dyn Fn() -> bool,
) -> Result<(usize, usize), MapError> {
    if tiles.len() > MAX_TERRAIN_CELLS {
        return Err(MapError::TerrainExtent);
    }
    let (mut width, mut height) = (0usize, 0usize);
    for (index, tile) in tiles.iter().enumerate() {
        if (index + 1).is_multiple_of(PARSE_CANCEL_LINES) && cancelled() {
            return Err(MapError::Cancelled);
        }
        width = width.max(usize::from(tile.x) + 1);
        height = height.max(usize::from(tile.y) + 1);
    }
    width
        .checked_mul(height)
        .filter(|&cells| cells <= MAX_TERRAIN_CELLS)
        .ok_or(MapError::TerrainExtent)?;
    Ok((width, height))
}

impl MapFile {
    /// Bound the declared tile rectangle before any coordinate-derived allocation.
    /// Programmatic callers must validate too; sparse/empty extents remain valid.
    pub fn terrain_dimensions(&self) -> Result<(usize, usize), MapError> {
        terrain_dimensions(&self.tiles, &|| false)
    }

    pub fn preview(&self) -> Result<Option<crate::MapPreview>, MapError> {
        self.preview_with_cancel(&|| false)
    }

    /// Decode an authored thumbnail, stopping between its text and pack blocks.
    pub fn preview_with_cancel(
        &self,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<crate::MapPreview>, MapError> {
        crate::MapPreview::parse_with_cancel(&self.ini, cancelled)
    }

    pub fn parse(text: &str) -> Result<MapFile, MapError> {
        Self::parse_with_cancel(text, &|| false)
    }

    /// Parse map text, packed terrain and placed records with cancellation checks.
    /// A cancelled parse returns no map.
    pub fn parse_with_cancel(
        text: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<MapFile, MapError> {
        let ini = IniFile::parse_with_cancel(text, cancelled).map_err(|_| MapError::Cancelled)?;
        let map = ini.section("Map").ok_or(MapError::MissingSection("Map"))?;
        let rect = |key: &'static str| -> Result<(i32, i32, i32, i32), MapError> {
            let mut fields = map.get(key).ok_or(MapError::BadValue(key))?.splitn(5, ',');
            let mut number = || {
                fields
                    .next()
                    .and_then(|field| field.trim().parse().ok())
                    .ok_or(MapError::BadValue(key))
            };
            let rectangle = (number()?, number()?, number()?, number()?);
            if fields.next().is_some() {
                return Err(MapError::BadValue(key));
            }
            Ok(rectangle)
        };
        let theater = map
            .get("Theater")
            .ok_or(MapError::BadValue("Theater"))?
            .trim()
            .to_string();
        let size = rect("Size")?;
        let local_size = rect("LocalSize").unwrap_or(size);

        let iso =
            pack(&ini, "IsoMapPack5", cancelled)?.ok_or(MapError::MissingSection("IsoMapPack5"))?;
        let raw = unpack_chunks_with_cancel(&iso, lzo1x_decompress, MAX_ISO_PACK_BYTES, cancelled)
            .map_err(|e| MapError::Pack("IsoMapPack5", e))?;
        // Retail packs are 11-byte entries plus a 4-byte zero trailer
        // (verified on all 234 retail maps; see docs/formats/map.md). Any
        // other shape is a corrupt or hostile pack, not a partial map.
        let Some(entries) = raw.strip_suffix(&[0; ISO_TRAILER_BYTES]) else {
            return Err(MapError::BadValue("IsoMapPack5"));
        };
        let (entries, remainder) = entries.as_chunks::<ISO_ENTRY_BYTES>();
        if !remainder.is_empty() {
            return Err(MapError::BadValue("IsoMapPack5"));
        }
        let mut tiles = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            if (index + 1).is_multiple_of(PARSE_CANCEL_LINES) && cancelled() {
                return Err(MapError::Cancelled);
            }
            let x = u16::from_le_bytes([entry[0], entry[1]]);
            let y = u16::from_le_bytes([entry[2], entry[3]]);
            // Zero-coordinate padding entries fill the end of the pack.
            if x == 0 && y == 0 {
                continue;
            }
            let tile = i32::from_le_bytes([entry[4], entry[5], entry[6], entry[7]]);
            tiles.push(IsoTile {
                x,
                y,
                // 0xFFFF / -1 are the clear tile in retail packs.
                tile: (tile >= 0 && tile != 0xFFFF).then_some(tile as u32),
                subtile: entry[8],
                level: entry[9],
            });
        }
        terrain_dimensions(&tiles, cancelled)?;

        let grid = OVERLAY_GRID * OVERLAY_GRID;
        let overlay = overlay_pack(&ini, "OverlayPack", grid, NO_OVERLAY, cancelled)?;
        let overlay_data = overlay_pack(&ini, "OverlayDataPack", grid, 0, cancelled)?;

        let terrain = parse_records(ini.section("Terrain"), cancelled, |key, value| {
            let (x, y) = parse_packed_cell(key)?;
            Some((x, y, value.trim().to_string()))
        })?;
        let objects = |section, fields_before_facing| {
            parse_records(ini.section(section), cancelled, |_, value| {
                parse_object(value, fields_before_facing)
            })
        };

        Ok(MapFile {
            theater,
            size,
            local_size,
            tiles,
            overlay,
            overlay_data,
            terrain,
            structures: objects("Structures", 0)?,
            units: objects("Units", 0)?,
            infantry: objects("Infantry", 2)?,
            aircraft: objects("Aircraft", 0)?,
            ini,
        })
    }

    pub fn overlay_at(&self, x: u16, y: u16) -> Option<(u8, u8)> {
        let i = usize::from(x) + usize::from(y) * OVERLAY_GRID;
        let o = *self.overlay.get(i)?;
        (o != NO_OVERLAY).then(|| (o, self.overlay_data.get(i).copied().unwrap_or(0)))
    }
}

/// Decode a pack section's numbered lines in key order.
fn pack(
    ini: &IniFile,
    section: &'static str,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<Vec<u8>>, MapError> {
    let Some(sec) = ini.section(section) else {
        return Ok(None);
    };
    let mut lines = Vec::new();
    let mut length = 0usize;
    for (index, (key, value)) in sec.entries.iter().enumerate() {
        if (index + 1).is_multiple_of(PARSE_CANCEL_LINES) && cancelled() {
            return Err(MapError::Pack(section, DecompressError::Cancelled));
        }
        if let Ok(number) = key.trim().parse::<u32>() {
            length = length
                .checked_add(value.len())
                .ok_or(MapError::BadValue(section))?;
            lines.push((number, value.as_str()));
        }
    }
    lines.sort_by_key(|(number, _)| *number);
    base64_decode_fragments(lines.into_iter().map(|(_, line)| line), length, cancelled)
        .map(Some)
        .map_err(|e| MapError::Pack(section, e))
}

fn overlay_pack(
    ini: &IniFile,
    section: &'static str,
    len: usize,
    fill: u8,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, MapError> {
    match pack(ini, section, cancelled)? {
        Some(data) => {
            let v = unpack_chunks_with_cancel(&data, lcw_decompress, len, cancelled)
                .map_err(|e| MapError::Pack(section, e))?;
            // Retail packs decode to exactly the 512x512 grid; a different
            // size means the pack is corrupt, not a smaller map.
            if v.len() != len {
                return Err(MapError::BadValue(section));
            }
            Ok(v)
        }
        None => Ok(vec![fill; len]),
    }
}

fn parse_records<T>(
    section: Option<&IniSection>,
    cancelled: &dyn Fn() -> bool,
    mut parse: impl FnMut(&str, &str) -> Option<T>,
) -> Result<Vec<T>, MapError> {
    let mut records = Vec::new();
    if let Some(section) = section {
        for (index, (key, value)) in section.entries.iter().enumerate() {
            if (index + 1).is_multiple_of(PARSE_CANCEL_LINES) && cancelled() {
                return Err(MapError::Cancelled);
            }
            if let Some(record) = parse(key, value) {
                records.push(record);
            }
        }
    }
    Ok(records)
}

/// Parse `owner,type,health,x,y,...`. Infantry has two fields before facing.
fn parse_object(value: &str, fields_before_facing: usize) -> Option<MapObject> {
    let mut fields = value.split(',').map(str::trim);
    let owner = fields.next()?;
    let kind = fields.next()?;
    let health = fields.next()?.parse().ok()?;
    let x = fields.next()?.parse().ok()?;
    let y = fields.next()?.parse().ok()?;
    let facing = fields
        .nth(fields_before_facing)
        .and_then(|f| f.parse().ok());
    Some(MapObject {
        owner: owner.to_string(),
        kind: kind.to_string(),
        health,
        x,
        y,
        facing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encode bytes as base64 for building synthetic packs.
    fn b64(data: &[u8]) -> String {
        const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut s = String::new();
        for c in data.chunks(3) {
            let n = (u32::from(c[0]) << 16)
                | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
                | u32::from(*c.get(2).unwrap_or(&0));
            for i in 0..4 {
                if i <= c.len() {
                    s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
                } else {
                    s.push('=');
                }
            }
        }
        s
    }

    fn iso_literal_chunk(bytes: &[u8]) -> Vec<u8> {
        // An extended LZO literal run, followed by the end marker.
        let length = bytes.len() - 19;
        let mut lzo = vec![0; 1 + length / 255];
        lzo.push((1 + length % 255) as u8);
        lzo.extend_from_slice(bytes);
        lzo.extend([0x11, 0, 0]);

        let mut chunk = u16::try_from(lzo.len()).unwrap().to_le_bytes().to_vec();
        chunk.extend(u16::try_from(bytes.len()).unwrap().to_le_bytes());
        chunk.extend(lzo);
        chunk
    }

    #[test]
    fn map_rectangles_require_four_fields_and_keep_local_size_fallback() {
        let pack = b64(&iso_literal_chunk(
            &[0; 2 * ISO_ENTRY_BYTES + ISO_TRAILER_BYTES],
        ));
        let parse = |size: &str, local: &str| {
            MapFile::parse(&format!(
                "[Map]\nTheater=TEMPERATE\nSize={size}\n{local}\n[IsoMapPack5]\n1={pack}\n"
            ))
        };
        let size = "-2147483648, +20, 2147483647, 48";
        let expected = (i32::MIN, 20, i32::MAX, 48);
        let map = parse(size, "LocalSize= 2, 4, 46, 40 ").unwrap();
        assert_eq!(map.size, expected);
        assert_eq!(map.local_size, (2, 4, 46, 40));
        assert_eq!(parse(size, "").unwrap().local_size, expected);

        let excess_fields = format!("0,0,50,50{}", ",0".repeat(32_768));
        for invalid in [
            "",
            "0,0,50",
            "0,0,50,50,",
            "0,0,2147483648,50",
            &excess_fields,
        ] {
            assert!(matches!(
                parse(invalid, ""),
                Err(MapError::BadValue("Size"))
            ));
            let local = format!("LocalSize={invalid}");
            assert_eq!(parse(size, &local).unwrap().local_size, expected);
        }
        println!("Four signed values retain their bounds. Too few, trailing, overflowing and 32,772 fields return the required Size error or the optional LocalSize fallback.");
    }

    #[test]
    fn packed_map_cells_do_not_wrap_terrain_coordinates() {
        let packed = b64(&iso_literal_chunk(
            &[0; 2 * ISO_ENTRY_BYTES + ISO_TRAILER_BYTES],
        ));
        let text = format!(
            "[Map]\nTheater=TEMPERATE\nSize=0,0,10,10\n[IsoMapPack5]\n1={packed}\n[Terrain]\n20010=TREE01\n65545009=WRAPPED\n-1=NEGATIVE\n"
        );
        let map = MapFile::parse(&text).unwrap();
        assert_eq!(map.terrain, [(10, 20, "TREE01".to_owned())]);
        assert_eq!(parse_packed_cell(" 65535999 "), Some((999, u16::MAX)));
        assert_eq!(parse_packed_cell("65536000"), None);
        assert_eq!(parse_packed_cell("-1"), None);
        println!("Packed cells keep the maximum valid coordinate and skip terrain records with values outside the cell range.");
    }

    #[test]
    fn parses_iso_pack_objects_and_terrain() {
        // One tile entry (x=10, y=20, tile 5, sub 1, level 3) as an LZO
        // literal run, wrapped in one chunk.
        let mut entry = Vec::new();
        entry.extend(10u16.to_le_bytes());
        entry.extend(20u16.to_le_bytes());
        entry.extend(5i32.to_le_bytes());
        entry.extend([1, 3, 0]);
        entry.extend([0, 0, 0, 0]); // 4-byte zero trailer
        let mut lzo = vec![17 + 15];
        lzo.extend(&entry);
        lzo.extend([0x11, 0, 0]);
        let mut chunk = Vec::new();
        chunk.extend((lzo.len() as u16).to_le_bytes());
        chunk.extend(15u16.to_le_bytes());
        chunk.extend(&lzo);
        let text = format!(
            "[Map]\nTheater=TEMPERATE\nSize=0,0,50,50\nLocalSize=2,4,46,40\n\
             [IsoMapPack5]\n1={}\n[Terrain]\n20010=TREE01\n\
             [Structures]\n0=Neutral,CAAIRP,256,80,96,64,None,0,0,1,0,0,None,None,None,0,0\n",
            b64(&chunk)
        );
        let map = MapFile::parse(&text).unwrap();
        assert_eq!(map.theater, "TEMPERATE");
        assert_eq!(map.local_size, (2, 4, 46, 40));
        assert_eq!(
            map.tiles,
            vec![IsoTile {
                x: 10,
                y: 20,
                tile: Some(5),
                subtile: 1,
                level: 3
            }]
        );
        assert_eq!(map.terrain, vec![(10, 20, "TREE01".to_string())]);
        assert_eq!(map.structures[0].kind, "CAAIRP");
        assert_eq!(
            (
                map.structures[0].x,
                map.structures[0].y,
                map.structures[0].facing
            ),
            (80, 96, Some(64))
        );
        assert!(map.overlay_at(10, 20).is_none());
    }

    #[test]
    fn placed_map_records_can_stop_after_ini_and_keep_order_on_retry() {
        use std::fmt::Write as _;

        let iso = b64(&[8, 0, 4, 0, 21, 0, 0, 0, 0, 0x11, 0, 0]);
        for section in ["Terrain", "Structures", "Units", "Infantry", "Aircraft"] {
            let mut text = format!(
                "[Map]\nTheater=TEMPERATE\nSize=0,0,50,50\n[IsoMapPack5]\n1={iso}\n[{section}]\n"
            );
            for index in 0..2 * PARSE_CANCEL_LINES {
                writeln!(&mut text, "bad{index}=invalid").unwrap();
            }
            if section == "Terrain" {
                text.push_str("20011=TREE02\n20010=TREE01\n");
            } else {
                let extra = if section == "Infantry" {
                    "0,Guard,"
                } else {
                    ""
                };
                writeln!(
                    &mut text,
                    "2=Neutral,Second,128,11,20,{extra}71{}\n1=Neutral,First,256,10,20",
                    ",unused".repeat(1024)
                )
                .unwrap();
            }
            let calls = std::cell::Cell::new(0);
            // The short terrain pack takes one check after the INI pass.
            let stop_at = text.lines().count() / PARSE_CANCEL_LINES + 2;
            assert!(matches!(
                MapFile::parse_with_cancel(&text, &|| {
                    calls.set(calls.get() + 1);
                    calls.get() >= stop_at
                }),
                Err(MapError::Cancelled)
            ));
            assert_eq!(calls.get(), stop_at);

            let map = MapFile::parse(&text).unwrap();
            let objects = match section {
                "Terrain" => {
                    assert_eq!(
                        map.terrain,
                        [(11, 20, "TREE02".into()), (10, 20, "TREE01".into())]
                    );
                    &[][..]
                }
                "Structures" => &map.structures[..],
                "Units" => &map.units[..],
                "Infantry" => &map.infantry[..],
                _ => &map.aircraft[..],
            };
            if section != "Terrain" {
                assert_eq!(objects.len(), 2);
                assert_eq!(
                    (objects[0].kind.as_str(), objects[0].facing),
                    ("Second", Some(71))
                );
                assert_eq!(
                    (objects[1].kind.as_str(), objects[1].facing),
                    ("First", None)
                );
            }
            println!("{section} stopped during placed-record conversion. Retry kept the valid records in order.");
        }
    }

    #[test]
    fn map_pack_decoding_can_stop_between_chunks_in_each_terrain_pack() {
        let chunk = |data: &[u8], size: u16| {
            let mut packed = (data.len() as u16).to_le_bytes().to_vec();
            packed.extend(size.to_le_bytes());
            packed.extend(data);
            packed
        };
        let mut iso = chunk(&[28, 10, 0, 20, 0, 5, 0, 0, 0, 1, 3, 0, 0x11, 0, 0], 11);
        iso.extend(chunk(&[21, 0, 0, 0, 0, 0x11, 0, 0], 4));
        let overlay = chunk(&[0xfe, 0, 0x80, NO_OVERLAY, 0x80], 32768).repeat(8);
        let overlay_data = chunk(&[0xfe, 0, 0x80, 7, 0x80], 32768).repeat(8);
        let text = format!(
            "[Map]\nTheater=TEMPERATE\nSize=0,0,50,50\n[IsoMapPack5]\n1={}\n\
             [OverlayPack]\n1={}\n[OverlayDataPack]\n1={}\n",
            b64(&iso),
            b64(&overlay),
            b64(&overlay_data)
        );

        for (second_chunk, section) in [
            (2, "IsoMapPack5"),
            (4, "OverlayPack"),
            (12, "OverlayDataPack"),
        ] {
            let checks = std::cell::Cell::new(0);
            let result = MapFile::parse_with_cancel(&text, &|| {
                checks.set(checks.get() + 1);
                checks.get() >= second_chunk
            });
            assert!(matches!(
                result,
                Err(MapError::Pack(name, DecompressError::Cancelled)) if name == section
            ));
            assert_eq!(checks.get(), second_chunk);
            println!("{section} stopped before its second chunk.");
        }

        let checks = std::cell::Cell::new(0);
        let map = MapFile::parse_with_cancel(&text, &|| {
            checks.set(checks.get() + 1);
            false
        })
        .unwrap();
        assert_eq!(checks.get(), 18);
        assert_eq!(map.tiles.len(), 1);
        assert_eq!(
            (map.tiles[0].x, map.tiles[0].y, map.tiles[0].level),
            (10, 20, 3)
        );
        assert_eq!(map.overlay, vec![NO_OVERLAY; MAX_TERRAIN_CELLS]);
        assert_eq!(map.overlay_data, vec![7; MAX_TERRAIN_CELLS]);
        println!("All 18 chunks decoded on retry with the expected tile and overlay grids.");
    }

    #[test]
    fn decoded_terrain_tiles_can_stop_during_conversion_and_extent_validation() {
        let tile_count = u16::try_from(2 * PARSE_CANCEL_LINES).unwrap();
        let mut raw = vec![0; ISO_ENTRY_BYTES];
        for x in (1..=tile_count).rev() {
            let tile = if x == 1 { -1 } else { i32::from(x) + 9 };
            raw.extend(x.to_le_bytes());
            raw.extend(2u16.to_le_bytes());
            raw.extend(tile.to_le_bytes());
            raw.extend([1, 3, 0]);
        }
        raw.extend([0; ISO_TRAILER_BYTES]);
        let text = format!(
            "[Map]\nTheater=TEMPERATE\nSize=0,0,50,50\n[IsoMapPack5]\n1={}\n",
            b64(&iso_literal_chunk(&raw))
        );

        // The text and base64 fit within one batch. The first call is for the
        // compressed chunk, followed by two tile conversion checks.
        for (stop_at, phase) in [(2, "tile conversion"), (4, "extent validation")] {
            let checks = std::cell::Cell::new(0);
            let result = MapFile::parse_with_cancel(&text, &|| {
                checks.set(checks.get() + 1);
                checks.get() >= stop_at
            });
            assert!(matches!(result, Err(MapError::Cancelled)), "{phase}");
            assert_eq!(checks.get(), stop_at);
            println!("Map parsing stopped during {phase}.");
        }

        let map = MapFile::parse(&text).unwrap();
        let expected = (1..=tile_count).rev().map(|x| IsoTile {
            x,
            y: 2,
            tile: (x != 1).then_some(u32::from(x) + 9),
            subtile: 1,
            level: 3,
        });
        assert!(map.tiles.iter().copied().eq(expected));
        assert_eq!(
            map.terrain_dimensions().unwrap(),
            (usize::from(tile_count) + 1, 3)
        );
        println!("Retry kept all {tile_count} tiles in order, skipped padding and preserved the clear tile and extent.");
    }

    #[test]
    fn map_text_decoding_can_stop_before_the_terrain_chunks() {
        let mut entry = Vec::new();
        entry.extend(10u16.to_le_bytes());
        entry.extend(20u16.to_le_bytes());
        entry.extend(5i32.to_le_bytes());
        entry.extend([1, 3, 0, 0, 0, 0, 0]);
        let mut lzo = vec![17 + 15];
        lzo.extend(&entry);
        lzo.extend([0x11, 0, 0]);
        let mut chunk = Vec::new();
        chunk.extend((lzo.len() as u16).to_le_bytes());
        chunk.extend(15u16.to_le_bytes());
        chunk.extend(&lzo);
        let body = format!(
            "[Map]\nTheater=TEMPERATE\nSize=0,0,50,50\n[IsoMapPack5]\n1={}\n",
            b64(&chunk)
        );
        let padded_lines = format!("{}{body}", "; pad\n".repeat(crate::ini::PARSE_CANCEL_LINES));
        let checks = std::cell::Cell::new(0);
        let error = MapFile::parse_with_cancel(&padded_lines, &|| {
            checks.set(checks.get() + 1);
            true
        })
        .unwrap_err();
        assert!(matches!(error, MapError::Cancelled), "{error}");
        assert_eq!(checks.get(), 1);
        assert_eq!(MapFile::parse(&padded_lines).unwrap().tiles[0].level, 3);

        let (header, encoded) = body.split_once("1=").unwrap();
        let (prefix, rest) = encoded.split_at(4);
        // Internal spaces survive INI trimming and are ignored by base64.
        let wide = format!(
            "{header}1={prefix}{}{rest}",
            " ".repeat(crate::compress::BASE64_CANCEL_BYTES)
        );
        let checks_of = |text: &str| {
            let checks = std::cell::Cell::new(0);
            MapFile::parse_with_cancel(text, &|| {
                checks.set(checks.get() + 1);
                false
            })
            .unwrap();
            checks.get()
        };
        assert_eq!(checks_of(&body), 1);
        assert_eq!(checks_of(&wide), 2);
        let checks = std::cell::Cell::new(0);
        let error = MapFile::parse_with_cancel(&wide, &|| {
            checks.set(checks.get() + 1);
            true
        })
        .unwrap_err();
        assert!(
            matches!(
                error,
                MapError::Pack("IsoMapPack5", DecompressError::Cancelled)
            ),
            "{error}"
        );
        assert_eq!(checks.get(), 1);
        assert_eq!(MapFile::parse(&wide).unwrap().tiles[0].level, 3);
        println!(
            "INI and base64 cancellation stopped before any terrain chunk. Retry kept the tile."
        );
    }

    #[test]
    fn map_pack_fragment_collection_cancels_and_keeps_numeric_order() {
        use std::fmt::Write as _;

        let mut text = "[IsoMapPack5]\n2=k=\n01=a\n1=G\ncomment=!\n".to_owned();
        for number in 3..=128 {
            writeln!(&mut text, "{number}=").unwrap();
        }
        let ini = IniFile::parse(&text);
        let checks = std::cell::Cell::new(0);
        assert!(matches!(
            pack(&ini, "IsoMapPack5", &|| {
                checks.set(checks.get() + 1);
                true
            }),
            Err(MapError::Pack("IsoMapPack5", DecompressError::Cancelled))
        ));
        assert_eq!(checks.get(), 1);
        assert_eq!(
            pack(&ini, "IsoMapPack5", &|| false).unwrap().unwrap(),
            b"hi"
        );
        println!("Map pack fragment collection stopped early. Retry retained numeric order and equal-key order.");
    }

    #[test]
    fn rejects_iso_pack_without_zero_trailer() {
        // Same pack as above but with the trailer bytes corrupted.
        let mut entry = Vec::new();
        entry.extend(10u16.to_le_bytes());
        entry.extend(20u16.to_le_bytes());
        entry.extend(5i32.to_le_bytes());
        entry.extend([1, 3, 0, 9, 9, 9, 9]);
        let mut lzo = vec![17 + 15];
        lzo.extend(&entry);
        lzo.extend([0x11, 0, 0]);
        let mut chunk = Vec::new();
        chunk.extend((lzo.len() as u16).to_le_bytes());
        chunk.extend(15u16.to_le_bytes());
        chunk.extend(&lzo);
        let text = format!(
            "[Map]\nTheater=TEMPERATE\nSize=0,0,50,50\n[IsoMapPack5]\n1={}\n",
            b64(&chunk)
        );
        assert!(matches!(
            MapFile::parse(&text),
            Err(MapError::BadValue("IsoMapPack5"))
        ));
    }

    #[test]
    fn rejects_short_overlay_pack() {
        // OverlayPack decoding to 3 bytes instead of the 512x512 grid.
        let lcw = [0x83, b'a', b'b', b'c', 0x80];
        let mut chunk = Vec::new();
        chunk.extend((lcw.len() as u16).to_le_bytes());
        chunk.extend(3u16.to_le_bytes());
        chunk.extend(lcw);
        // Minimal valid iso pack: just the trailer.
        let mut iso_lzo = vec![17 + 4, 0, 0, 0, 0, 0x11, 0, 0];
        let mut iso_chunk = Vec::new();
        iso_chunk.extend((iso_lzo.len() as u16).to_le_bytes());
        iso_chunk.extend(4u16.to_le_bytes());
        iso_chunk.append(&mut iso_lzo);
        let text = format!(
            "[Map]\nTheater=TEMPERATE\nSize=0,0,50,50\n[IsoMapPack5]\n1={}\n[OverlayPack]\n1={}\n",
            b64(&iso_chunk),
            b64(&chunk)
        );
        assert!(matches!(
            MapFile::parse(&text),
            Err(MapError::BadValue("OverlayPack"))
        ));
    }

    #[test]
    fn terrain_and_overlay_packs_enforce_their_output_boundaries() {
        let header = "[Map]\nTheater=TEMPERATE\nSize=0,0,50,50\n";

        let mut raw = vec![0; MAX_ISO_PACK_BYTES];
        // One ordinary tile, followed by zero-coordinate padding and trailer.
        raw[..4].copy_from_slice(&[1, 0, 1, 0]);
        let mut iso = Vec::new();
        for bytes in raw.chunks(60 * 1024) {
            iso.extend(iso_literal_chunk(bytes));
        }

        let exact_iso = format!("{header}[IsoMapPack5]\n1={}\n", b64(&iso));
        let exact_map = MapFile::parse(&exact_iso).unwrap();
        assert_eq!(exact_map.tiles.len(), 1);
        assert_eq!((exact_map.tiles[0].x, exact_map.tiles[0].y), (1, 1));
        iso.extend([1, 0, 1, 0, 0]);
        let over_iso = format!("{header}[IsoMapPack5]\n1={}\n", b64(&iso));
        assert!(matches!(
            MapFile::parse(&over_iso),
            Err(MapError::Pack(
                "IsoMapPack5",
                DecompressError::OutputLimit {
                    limit: MAX_ISO_PACK_BYTES
                }
            ))
        ));
        println!("IsoMapPack5 decoded at {MAX_ISO_PACK_BYTES} bytes and rejected the next chunk.");

        let iso = b64(&[8, 0, 4, 0, 21, 0, 0, 0, 0, 0x11, 0, 0]);
        let prefix = format!("{header}[IsoMapPack5]\n1={iso}\n");
        let overlay = [5, 0, 0, 0x80, 0xfe, 0, 0x80, 7, 0x80].repeat(8);
        let exact = b64(&overlay);
        let mut over = overlay;
        over.extend([1, 0, 1, 0, 0x81]);
        let over = b64(&over);
        for section in ["OverlayPack", "OverlayDataPack"] {
            let map = MapFile::parse(&format!("{prefix}[{section}]\n1={exact}\n")).unwrap();
            let bytes = if section == "OverlayPack" {
                map.overlay
            } else {
                map.overlay_data
            };
            assert_eq!(bytes, vec![7; MAX_TERRAIN_CELLS]);
            assert!(matches!(
                MapFile::parse(&format!("{prefix}[{section}]\n1={over}\n")),
                Err(MapError::Pack(name, DecompressError::OutputLimit { limit: MAX_TERRAIN_CELLS }))
                    if name == section
            ));
            println!("{section} decoded at {MAX_TERRAIN_CELLS} bytes and rejected the next chunk.");
        }
    }
}

#[cfg(test)]
mod extent_tests;
