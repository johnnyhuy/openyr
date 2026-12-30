//! Battlefield shroud and fog boundary masks.
//!
//! `SHROUD.SHP` and `FOG.SHP` are 60 by 30 cell diamonds. Palette index 127
//! leaves the cell colour, a lower index darkens toward black, and 254 sits
//! outside the diamond. Frames 0-15 are the four orthogonal neighbours as
//! bits in the order -Y, +X, +Y, -X. Frames 16-31 add exposed corners.
//! Frames 32-46 cover all non-empty combinations of diagonal neighbours.
//! See docs/formats/radar.md for the installed sheet measurements.

use yr_assets::AssetFs;
use yr_formats::ShpFile;

pub const MASK_W: i32 = 60;
pub const MASK_H: i32 = 30;
const OUTSIDE: u8 = 254;

pub struct BoundarySheet {
    frames: Vec<Vec<u8>>,
}

impl BoundarySheet {
    /// Accept a 60 by 30 sheet. A short file still parses. Sampling a missing
    /// frame returns none so the caller keeps the hard edge.
    pub fn parse(data: &[u8]) -> Option<Self> {
        Self::parse_with_cancel(data, &|| false).expect("decoding without cancellation")
    }

    fn parse_with_cancel(
        data: &[u8],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Self>, String> {
        let Ok(shp) = ShpFile::parse(data) else {
            return Ok(None);
        };
        if i32::from(shp.width) != MASK_W || i32::from(shp.height) != MASK_H {
            return Ok(None);
        }
        let mut frames = Vec::with_capacity(shp.frames.len());
        for index in 0..shp.frames.len() {
            crate::check_render_cancel(cancelled)?;
            let Ok(canvas) = shp.decode_frame_canvas(index) else {
                return Ok(None);
            };
            if canvas.len() != (MASK_W * MASK_H) as usize {
                return Ok(None);
            }
            frames.push(canvas);
        }
        Ok(Some(Self { frames }))
    }

    /// `None` when the sample is outside the sheet, the frame is missing, or
    /// the index is the outside-diamond sentinel.
    pub fn sample(&self, frame: usize, x: i32, y: i32) -> Option<u8> {
        if !(0..MASK_W).contains(&x) || !(0..MASK_H).contains(&y) {
            return None;
        }
        let pixels = self.frames.get(frame)?;
        let index = pixels[(y * MASK_W + x) as usize];
        (index != OUTSIDE).then_some(index)
    }

    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }
}

pub struct BoundaryMasks {
    pub shroud: BoundarySheet,
    pub fog: BoundarySheet,
}

impl BoundaryMasks {
    pub fn new(shroud: BoundarySheet, fog: BoundarySheet) -> Self {
        Self { shroud, fog }
    }

    /// Lower indices are darker. Keep each transition independent, including
    /// when one of the frames is absent in an authored sheet.
    pub fn sample(&self, edge: BoundaryEdge, x: i32, y: i32) -> Option<u8> {
        let read = |sheet: &BoundarySheet, frame: u8| {
            if frame == 0 {
                None
            } else {
                sheet.sample(usize::from(frame), x, y)
            }
        };
        match (read(&self.shroud, edge.shroud), read(&self.fog, edge.fog)) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }
}

/// Both files must be present and the right size. Otherwise the battlefield
/// keeps today's hard edge.
pub fn load_boundary_masks(gamedir: &str) -> Option<BoundaryMasks> {
    let fs = AssetFs::open(std::path::Path::new(gamedir)).ok()?;
    prepare_boundary_masks(&fs, &|| false).expect("decoding without cancellation")
}

/// Decode match masks from the base catalog, checking cancellation between frames.
pub fn prepare_boundary_masks(
    fs: &AssetFs,
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<BoundaryMasks>, String> {
    let Some(shroud) = fs.read_base("SHROUD.SHP") else {
        return Ok(None);
    };
    let Some(fog) = fs.read_base("FOG.SHP") else {
        return Ok(None);
    };
    let Some(shroud) = BoundarySheet::parse_with_cancel(shroud, cancelled)? else {
        return Ok(None);
    };
    Ok(
        BoundarySheet::parse_with_cancel(fog, cancelled)?
            .map(|fog| BoundaryMasks::new(shroud, fog)),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundaryEdge {
    // Zero means no transition on this sheet.
    shroud: u8,
    fog: u8,
}

impl BoundaryEdge {
    pub fn is_shroud_only(self) -> bool {
        self.shroud != 0 && self.fog == 0
    }
}

/// Ranks are 0 for clear, 1 for remembered fog, and 2 for unexplored.
/// Edges run clockwise from -Y. Corners run clockwise from screen north.
pub fn boundary_edge(self_rank: u8, ortho: [u8; 4], diag: [u8; 4]) -> Option<BoundaryEdge> {
    if self_rank >= 2 {
        return None;
    }
    let mut shroud = 0u8;
    let mut fog = 0u8;
    for (bit, rank) in ortho.into_iter().chain(diag).enumerate() {
        match rank {
            2 => shroud |= 1 << bit,
            1 if self_rank == 0 => fog |= 1 << bit,
            _ => {}
        }
    }
    if shroud | fog == 0 {
        return None;
    }
    Some(BoundaryEdge {
        shroud: frame_for(shroud & 15, shroud >> 4),
        fog: frame_for(fog & 15, fog >> 4),
    })
}

fn frame_for(edges: u8, diagonal: u8) -> u8 {
    // An edge already reaches both its corners.
    let corners = diagonal & !(edges | (edges << 1) | (edges >> 3));
    match (edges, corners) {
        (edges, 0) => edges,
        (1, 4) => 16,
        (2, 8) => 17,
        (3, 8) => 18,
        (4, 1) => 19,
        (6, 1) => 20,
        (8, 2) => 21,
        (9, 4) => 22,
        (12, 2) => 23,
        (1, 8) => 24,
        (2, 1) => 25,
        (4, 2) => 26,
        (8, 4) => 27,
        (1, 12) => 28,
        (2, 9) => 29,
        (4, 3) => 30,
        (8, 6) => 31,
        (0, 1) => 32,
        (0, 2) => 33,
        (0, 4) => 34,
        (0, 8) => 35,
        (0, 3) => 36,
        (0, 6) => 37,
        (0, 12) => 38,
        (0, 9) => 39,
        (0, 7) => 40,
        (0, 14) => 41,
        (0, 13) => 42,
        (0, 11) => 43,
        (0, 5) => 44,
        (0, 10) => 45,
        (0, 15) => 46,
        _ => unreachable!("all possible edge and corner combinations are covered"),
    }
}

pub fn shade_toward_black(color: [u8; 4], index: u8) -> [u8; 4] {
    if index >= 127 {
        return color;
    }
    // The edge captures have RGB565 steps. Scale in those channel
    // widths so that the darkest samples reach zero together.
    let scale = u16::from(index >> 1);
    let shade =
        |channel: u8, shift: u32| ((u16::from(channel >> shift) * scale / 63) as u8) << shift;
    [
        shade(color[0], 3),
        shade(color[1], 2),
        shade(color[2], 3),
        color[3],
    ]
}

/// Keep the interior gradient on its native row. Clamp the top sample
/// in each column past the sheet's padding, including at reduced scale.
pub fn boundary_mask_pixel(
    origin: (i32, i32),
    scale: u32,
    cell: (u16, u16),
    level: u8,
    buffer: (i32, i32),
) -> (i32, i32) {
    boundary_sample(origin, scale, cell, level, buffer).owner
}

pub struct BoundarySample {
    pub owner: (i32, i32),
    /// The adjacent mask covers the first ground sample in each column.
    /// The side is 0 for upper left and 1 for upper right.
    pub upper: Option<(usize, i32, i32)>,
}

pub fn boundary_sample(
    origin: (i32, i32),
    scale: u32,
    cell: (u16, u16),
    level: u8,
    buffer: (i32, i32),
) -> BoundarySample {
    let scale = i32::from(u16::try_from(scale.max(1)).unwrap_or(u16::MAX));
    let full_x = origin.0.saturating_add(buffer.0.saturating_mul(scale));
    let full_y = origin.1.saturating_add(buffer.1.saturating_mul(scale));
    let (cx, cy) = super::cell_screen(cell.0, cell.1, level);
    let x = full_x.saturating_sub(cx - super::HALF_W);
    let y = full_y.saturating_sub(cy);
    if !(0..MASK_W).contains(&x) {
        return BoundarySample {
            owner: (x, y),
            upper: None,
        };
    }
    // A TMP extra can rise above its cell. Its depth continues the nearest
    // edge of the same column. The diamond widens by two pixels per side.
    let top = MASK_H / 2 - x.min(MASK_W - 1 - x) / 2;
    let upper = (y == top - 1).then(|| {
        let side = usize::from(x >= MASK_W / 2);
        (side, (x + MASK_W / 2) % MASK_W, y + MASK_H / 2)
    });
    BoundarySample {
        owner: (x, y.clamp(top, MASK_H - top)),
        upper,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw_sheet(frames: &[Vec<u8>]) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend(0u16.to_le_bytes());
        data.extend(60u16.to_le_bytes());
        data.extend(30u16.to_le_bytes());
        data.extend((frames.len() as u16).to_le_bytes());
        let mut offset = 8 + frames.len() * 24;
        for frame in frames {
            data.extend(0u16.to_le_bytes());
            data.extend(0u16.to_le_bytes());
            data.extend(60u16.to_le_bytes());
            data.extend(30u16.to_le_bytes());
            data.extend(1u32.to_le_bytes());
            data.extend([0; 8]);
            data.extend((offset as u32).to_le_bytes());
            offset += frame.len();
        }
        for frame in frames {
            data.extend(frame);
        }
        data
    }

    #[test]
    fn boundary_mask_preparation_cancels_between_frames_and_retries() {
        let sheet = |value| {
            let frames: [_; 3] = std::array::from_fn(|_| vec![value; (MASK_W * MASK_H) as usize]);
            raw_sheet(&frames)
        };
        let shroud = sheet(48);
        let fog = sheet(80);
        let files = |fog: Vec<u8>| {
            AssetFs::from_files(vec![
                ("SHROUD.SHP".into(), shroud.clone()),
                ("FOG.SHP".into(), fog),
            ])
        };
        let fs = files(fog);
        let calls = std::cell::Cell::new(0);
        let error = prepare_boundary_masks(&fs, &|| {
            calls.set(calls.get() + 1);
            calls.get() == 5
        })
        .err()
        .unwrap();
        assert_eq!(error, "Map rendering cancelled");
        assert_eq!(calls.get(), 5);
        let masks = prepare_boundary_masks(&fs, &|| false).unwrap().unwrap();
        assert_eq!(masks.shroud.sample(2, 20, 10), Some(48));
        assert_eq!(masks.fog.sample(2, 20, 10), Some(80));
        assert!(prepare_boundary_masks(&files(vec![0]), &|| false)
            .unwrap()
            .is_none());
    }

    #[test]
    fn all_neighbourhoods_keep_the_corners_not_covered_by_edges() {
        let mut patterns = [None; 47];
        for bits in 0..=255u8 {
            let mut exposed = bits;
            for (side, corners) in [(1, 0x30), (2, 0x60), (4, 0xc0), (8, 0x90)] {
                if bits & side != 0 {
                    exposed &= !corners;
                }
            }
            let ranks = |offset: usize| {
                std::array::from_fn(|i| {
                    if (bits >> (offset + i)) & 1 != 0 {
                        2
                    } else {
                        0
                    }
                })
            };
            let edge = boundary_edge(0, ranks(0), ranks(4));
            assert_eq!(edge.is_none(), bits == 0);
            let frame = edge.map_or(0, |e| usize::from(e.shroud));
            assert_eq!(*patterns[frame].get_or_insert(exposed), exposed);
        }
        assert!(patterns.iter().all(Option::is_some));
        assert_eq!(frame_for(1, 15), 28);
        assert_eq!(frame_for(1, 4), 16);
        assert_eq!(frame_for(0, 10), 45);
        assert_eq!(frame_for(0, 15), 46);
    }

    #[test]
    fn mixed_fog_and_shroud_darken_their_own_sides_and_overlap_once() {
        let mut black = vec![vec![127; 1800]; 35];
        let mut fog = vec![vec![127; 1800]; 3];
        let p = 15 * 60 + 27;
        black[34][p..p + 3].copy_from_slice(&[127, 4, 16]);
        fog[2][p..p + 3].copy_from_slice(&[64, 127, 80]);
        let sheet = |f: &[Vec<u8>]| BoundarySheet::parse(&raw_sheet(f)).unwrap();
        let masks = BoundaryMasks::new(sheet(&black), sheet(&fog));
        let side = [0, 1, 0, 0];
        let corner = [0, 0, 2, 0];
        let edge = boundary_edge(0, side, corner).unwrap();
        assert_eq!(edge, BoundaryEdge { shroud: 34, fog: 2 });
        assert_eq!(masks.sample(edge, 27, 15), Some(64));
        assert_eq!(masks.sample(edge, 28, 15), Some(4));
        assert_eq!(masks.sample(edge, 29, 15), Some(16));
        assert_eq!(
            boundary_edge(1, side, corner),
            boundary_edge(0, [0; 4], corner)
        );
        assert_eq!(boundary_edge(1, side, corner).unwrap().fog, 0);
        assert_eq!(boundary_edge(2, side, corner), None);
        assert_eq!(boundary_edge(0, [0; 4], [0; 4]), None);
        let short = BoundaryMasks::new(sheet(&black[..1]), sheet(&fog));
        assert_eq!(short.sample(edge, 29, 15), Some(80));
    }

    #[test]
    fn shade_keeps_neutral_indexes_and_blackens_a_zero() {
        let color = [15, 20, 25, 255];
        assert_eq!(shade_toward_black(color, 127), color);
        assert_eq!(shade_toward_black(color, 254), color);
        assert_eq!(shade_toward_black(color, 0), [0, 0, 0, 255]);
        assert_eq!(shade_toward_black(color, 64), [0, 8, 8, 255]);
        assert_eq!(
            shade_toward_black([255, 255, 255, 77], 64),
            [120, 128, 120, 77]
        );
        assert_eq!(shade_toward_black([119, 95, 63, 77], 2), [0, 0, 0, 77]);
    }

    #[test]
    fn parse_rejects_the_wrong_canvas_and_skips_the_outside_sentinel() {
        assert!(BoundarySheet::parse(&[0, 0, 1, 0, 1, 0, 1, 0]).is_none());
        let mut frame = vec![127u8; 60 * 30];
        frame[0] = 254;
        frame[15 * 60 + 30] = 8;
        let sheet = BoundarySheet::parse(&raw_sheet(&[frame])).unwrap();
        assert!(sheet.sample(0, 0, 0).is_none());
        assert_eq!(sheet.sample(0, 30, 15), Some(8));
        assert!(sheet.sample(0, 30, 30).is_none());
        assert!(sheet.sample(1, 30, 15).is_none());
        assert!(sheet.sample(0, 60, 0).is_none());
        assert!(sheet.sample(0, -1, 0).is_none());
    }

    #[test]
    fn retail_shroud_and_fog_sheets_darken_the_known_edges() {
        let Some(dir) = crate::retail_support::install_dir() else {
            return;
        };
        let fs = AssetFs::open(&dir).unwrap();
        let masks = load_boundary_masks(dir.to_str().unwrap()).expect("retail boundary masks");
        assert!(fs.read("SHROUD.SHP").is_some());
        assert_eq!(masks.shroud.frame_count(), 96);
        assert_eq!(masks.fog.frame_count(), 96);
        assert!(masks.shroud.sample(0, 0, 0).is_none());
        assert_eq!(masks.shroud.sample(0, 30, 15), Some(127));
        assert_eq!(masks.fog.sample(0, 30, 15), Some(127));
        let shroud_core = masks.shroud.sample(15, 30, 15).unwrap();
        let fog_core = masks.fog.sample(15, 30, 15).unwrap();
        assert!(shroud_core < 127);
        assert!(fog_core > shroud_core);
        assert_eq!(masks.shroud.sample(2, 0, 15), Some(127));
        assert!(masks.shroud.sample(2, 59, 15).unwrap() < 127);
        assert!(masks.fog.sample(2, 59, 15).unwrap() > masks.shroud.sample(2, 59, 15).unwrap());
        assert!(
            masks.shroud.sample(34, 30, 29).unwrap() < masks.shroud.sample(32, 30, 29).unwrap()
        );
        println!(
            "Retail SHROUD.SHP and FOG.SHP are 60 by 30. Frame 2 darkens +X, frame 34 darkens the bottom, and fog stays lighter than shroud at the same edge."
        );
    }

    fn diamond() -> yr_formats::TmpFile {
        yr_formats::TmpFile {
            cells_x: 1,
            cells_y: 1,
            tile_width: 60,
            tile_height: 30,
            tiles: vec![None],
        }
    }

    #[test]
    fn boundary_coverage_matches_every_sample_of_a_raised_tmp_diamond() {
        let (cx, cy) = super::super::cell_screen(12, 14, 3);
        let origin = (cx - 30, cy);
        let mut sheet = vec![254; 1800];
        for (y, x, w) in diamond().diamond_rows() {
            if w == 0 {
                continue;
            }
            let start = ((y + 1) * 60 + x) as usize;
            sheet[start..start + w as usize].fill(55);
        }
        let sheet = BoundarySheet::parse(&raw_sheet(&[sheet])).unwrap();
        for scale in [1, 2, 4] {
            let mut missed = 0;
            let mut count = 0;
            for (y, x, w) in diamond().diamond_rows() {
                for col in x..x + w {
                    if y % scale != 0 || col % scale != 0 {
                        continue;
                    }
                    let pos = ((col / scale) as i32, (y / scale) as i32);
                    let (u, v) = boundary_mask_pixel(origin, scale, (12, 14), 3, pos);
                    missed += usize::from(sheet.sample(0, u, v) != Some(55));
                    count += 1;
                }
            }
            assert_eq!(missed, 0, "scale {scale}, {count} terrain pixels");
        }
    }

    #[test]
    fn flat_top_samples_reach_the_last_row_in_both_neighbouring_masks() {
        let (cx, cy) = super::super::cell_screen(9, 5, 2);
        let origin = (cx - 30, cy);
        let mut count = [0; 2];
        for (row, x, width) in diamond().diamond_rows() {
            for col in x..x + width {
                let pos = (col as i32, row as i32);
                let sample = boundary_sample(origin, 1, (9, 5), 2, pos);
                let shared = row < 15 && (col < x + 2 || col + 2 >= x + width);
                assert_eq!(sample.upper.is_some(), shared);
                if let Some((side, u, v)) = sample.upper {
                    let cell = [(8, 5), (9, 4)][side];
                    assert_eq!((u, v), boundary_mask_pixel(origin, 1, cell, 2, pos));
                    assert_eq!(v, 15 + u.min(59 - u) / 2);
                    count[side] += 1;
                }
            }
        }
        assert_eq!(count, [30, 30]);
    }

    #[test]
    fn opening_sight_keeps_interior_rows_aligned_after_downscaling() {
        let (cx, cy) = super::super::cell_screen(65, 20, 2);
        for scale in [1, 2, 4] {
            let sample =
                |y| boundary_mask_pixel((cx - 30, cy), scale, (65, 20), 2, (28 / scale as i32, y));
            assert_eq!(sample(0), (28, 1));
            assert_eq!(sample(12 / scale as i32), (28, 12));
            assert_eq!(sample(24 / scale as i32), (28, 24));
        }
    }

    #[test]
    fn raised_extras_follow_the_first_and_last_pixel_in_each_diamond_column() {
        let (cx, cy) = super::super::cell_screen(116, 154, 9);
        let rows = diamond().diamond_rows();
        for scale in [1, 2, 4] {
            for x in (0..60u32).step_by(scale as usize) {
                let mut column = rows
                    .iter()
                    .filter(|&&(_, left, w)| (left..left + w).contains(&x));
                let first = column.next().unwrap().0 as i32 + 1;
                let last = column.next_back().map_or(first, |r| r.0 as i32 + 1);
                for (dy, expected) in [(-16, first), (32, last)] {
                    let projected = boundary_mask_pixel(
                        (cx - 30, cy + dy),
                        scale,
                        (116, 154),
                        9,
                        ((x / scale) as i32, 0),
                    );
                    assert_eq!(projected, (x as i32, expected));
                }
            }
        }
    }

    #[test]
    fn retail_eb2_slope_projects_opaque_extras_to_their_tmp_depth() {
        let Some(dir) = crate::retail_support::install_dir() else {
            return;
        };
        let mut fs = AssetFs::open(&dir).unwrap();
        fs.set_theater(yr_assets::Theater::Temperate);
        let slope = yr_formats::TmpFile::parse(fs.read("SLOPE12.TEM").unwrap()).unwrap();
        let cell = slope.tiles[0].as_ref().unwrap();
        let extra = cell.extra.as_ref().unwrap();
        let depth = extra.depth.as_ref().unwrap();
        let (cx, cy) = super::super::cell_screen(116, 154, 9);
        let origin = (cx - 30 + extra.x - cell.x, cy + extra.y - cell.y);
        let mut checked = 0;
        for (off, &colour) in extra.pixels.iter().enumerate() {
            if colour == 0 {
                continue;
            }
            let xy = (
                (off % extra.width as usize) as i32,
                (off / extra.width as usize) as i32,
            );
            let (_, y) = boundary_mask_pixel(origin, 1, (116, 154), 9, xy);
            assert_eq!(y, 30 - i32::from(depth[off]), "extra pixel {xy:?}");
            checked += 1;
        }
        assert!(checked > 0);
    }

    #[test]
    fn boundary_retail_edges_and_corners_agree_for_all_256_neighbourhoods() {
        let Some(dir) = crate::retail_support::install_dir() else {
            return;
        };
        let masks = load_boundary_masks(dir.to_str().unwrap()).unwrap();
        // An edge midpoint belongs to that neighbour alone. A corner can
        // be covered by the diagonal or by either edge that meets there.
        let probes = [
            (44, 8, 1),
            (44, 21, 2),
            (15, 21, 4),
            (15, 8, 8),
            (30, 1, 0x19),
            (56, 14, 0x23),
            (30, 27, 0x46),
            (3, 14, 0x8c),
        ];
        let mut bad = 0;
        let mut patterns = std::collections::BTreeSet::new();
        for bits in 0..=255u8 {
            let frame = usize::from(frame_for(bits & 15, bits >> 4));
            patterns.insert(frame);
            for (sheet, cut) in [(&masks.shroud, 35), (&masks.fog, 82)] {
                for (x, y, mask) in probes {
                    let value = sheet.sample(frame, x, y).unwrap();
                    bad += usize::from((value < cut) != (bits & mask != 0));
                }
            }
        }
        println!(
            "{} distinct frames, {bad} mismatches across 4096 probes.",
            patterns.len()
        );
        assert_eq!(bad, 0);
        assert_eq!(patterns.len(), 47);
    }
}
