//! Battlefield shroud and fog boundary masks.
//!
//! `SHROUD.SHP` and `FOG.SHP` are 60 by 30 cell diamonds. Palette index 127
//! leaves the cell colour, a lower index darkens toward black, and 254 sits
//! outside the diamond. Frames 0-15 are the four orthogonal neighbours as
//! bits: bit 0 is -Y, bit 1 is +X, bit 2 is +Y, bit 3 is -X. Frames 32-35
//! are one diagonal (top, right, bottom, left). Adjacent diagonal pairs are
//! 36-39. Any other diagonal mix is frame 44. Frames 16-31 and 40-43 are
//! unused. Orthogonal neighbours win over diagonals because those frames
//! already cover the corners.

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
        let shp = ShpFile::parse(data).ok()?;
        if i32::from(shp.width) != MASK_W || i32::from(shp.height) != MASK_H {
            return None;
        }
        let mut frames = Vec::with_capacity(shp.frames.len());
        for index in 0..shp.frames.len() {
            let canvas = shp.decode_frame_canvas(index).ok()?;
            if canvas.len() != (MASK_W * MASK_H) as usize {
                return None;
            }
            frames.push(canvas);
        }
        Some(Self { frames })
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
}

/// Both files must be present and the right size. Otherwise the battlefield
/// keeps today's hard edge.
pub fn load_boundary_masks(gamedir: &str) -> Option<BoundaryMasks> {
    let fs = AssetFs::open(std::path::Path::new(gamedir)).ok()?;
    let shroud = BoundarySheet::parse(fs.read("SHROUD.SHP")?)?;
    let fog = BoundarySheet::parse(fs.read("FOG.SHP")?)?;
    Some(BoundaryMasks::new(shroud, fog))
}

#[derive(Clone, Copy)]
pub struct BoundaryEdge {
    /// Use `SHROUD.SHP` when any worse neighbour is unexplored. Otherwise the
    /// worse neighbour is only explored fog and the sheet is `FOG.SHP`.
    pub shroud: bool,
    pub frame: usize,
}

/// Ranks are 0 for visible or fog-off explored, 1 for fogged explored, and
/// 2 for unexplored. A neighbour matters only when its rank is higher.
/// Orthogonal bits follow `-Y, +X, +Y, -X`. Diagonal bits follow top, right,
/// bottom, left.
pub fn boundary_edge(self_rank: u8, ortho: [u8; 4], diag: [u8; 4]) -> Option<BoundaryEdge> {
    let mut orthogonal = 0u8;
    let mut diagonal = 0u8;
    let mut shroud = false;
    for (bit, rank) in ortho.iter().enumerate() {
        if *rank > self_rank {
            orthogonal |= 1 << bit;
            shroud |= *rank >= 2;
        }
    }
    for (bit, rank) in diag.iter().enumerate() {
        if *rank > self_rank {
            if orthogonal == 0 {
                diagonal |= 1 << bit;
            }
            shroud |= *rank >= 2;
        }
    }
    if orthogonal == 0 && diagonal == 0 {
        return None;
    }
    Some(BoundaryEdge {
        shroud,
        frame: frame_for(orthogonal, diagonal),
    })
}

pub fn frame_for(orthogonal: u8, diagonal: u8) -> usize {
    if orthogonal != 0 {
        return usize::from(orthogonal & 0x0f);
    }
    match diagonal & 0x0f {
        0b0001 => 32,
        0b0010 => 33,
        0b0100 => 34,
        0b1000 => 35,
        0b0011 => 36,
        0b0110 => 37,
        0b1100 => 38,
        0b1001 => 39,
        0 => 0,
        _ => 44,
    }
}

pub fn shade_toward_black(color: [u8; 4], index: u8) -> [u8; 4] {
    if index >= 127 {
        return color;
    }
    let scale = u16::from(index);
    [
        ((u16::from(color[0]) * scale) / 127) as u8,
        ((u16::from(color[1]) * scale) / 127) as u8,
        ((u16::from(color[2]) * scale) / 127) as u8,
        color[3],
    ]
}

/// Local mask coordinate of a background-buffer pixel. The mask origin is the
/// top-left of that cell's diamond, including its height level.
pub fn boundary_mask_pixel(
    origin: (i32, i32),
    scale: u32,
    cell: (u16, u16),
    level: u8,
    buffer: (i32, i32),
) -> (i32, i32) {
    let scale = i32::from(u16::try_from(scale.max(1)).unwrap_or(u16::MAX));
    let full_x = origin.0.saturating_add(buffer.0.saturating_mul(scale));
    let full_y = origin.1.saturating_add(buffer.1.saturating_mul(scale));
    let (cx, cy) = super::cell_screen(cell.0, cell.1, level);
    (full_x - (cx - super::HALF_W), full_y - cy)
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
    fn frame_bits_prefer_orthogonals_and_collapse_diagonal_mixes() {
        assert_eq!(frame_for(0, 0), 0);
        assert_eq!(frame_for(0b0001, 0b1111), 1);
        assert_eq!(frame_for(0b0010, 0), 2);
        assert_eq!(frame_for(0b0100, 0), 4);
        assert_eq!(frame_for(0b1000, 0), 8);
        assert_eq!(frame_for(0b1111, 0), 15);
        assert_eq!(frame_for(0, 0b0001), 32);
        assert_eq!(frame_for(0, 0b0010), 33);
        assert_eq!(frame_for(0, 0b0100), 34);
        assert_eq!(frame_for(0, 0b1000), 35);
        assert_eq!(frame_for(0, 0b0011), 36);
        assert_eq!(frame_for(0, 0b0110), 37);
        assert_eq!(frame_for(0, 0b1100), 38);
        assert_eq!(frame_for(0, 0b1001), 39);
        assert_eq!(frame_for(0, 0b0101), 44);
        assert_eq!(frame_for(0, 0b1111), 44);
    }

    #[test]
    fn edge_selection_uses_shroud_when_any_worse_neighbour_is_unexplored() {
        let shroud_side = boundary_edge(0, [0, 2, 0, 0], [0, 0, 0, 0]).unwrap();
        assert!(shroud_side.shroud);
        assert_eq!(shroud_side.frame, 2);
        let fog_side = boundary_edge(0, [0, 1, 0, 0], [0, 0, 0, 0]).unwrap();
        assert!(!fog_side.shroud);
        assert_eq!(fog_side.frame, 2);
        let mixed = boundary_edge(0, [0, 1, 0, 0], [0, 0, 2, 0]).unwrap();
        assert!(mixed.shroud);
        assert_eq!(mixed.frame, 2);
        let diagonal = boundary_edge(0, [0, 0, 0, 0], [0, 0, 2, 0]).unwrap();
        assert!(diagonal.shroud);
        assert_eq!(diagonal.frame, 34);
        let fog_corner = boundary_edge(0, [0, 0, 0, 0], [0, 0, 1, 0]).unwrap();
        assert!(!fog_corner.shroud);
        assert_eq!(fog_corner.frame, 34);
        assert!(boundary_edge(0, [0, 0, 0, 0], [0, 0, 0, 0]).is_none());
        assert!(boundary_edge(2, [2, 2, 2, 2], [2, 2, 2, 2]).is_none());
        let opposite = boundary_edge(0, [0, 0, 0, 0], [2, 0, 2, 0]).unwrap();
        assert_eq!(opposite.frame, 44);
    }

    #[test]
    fn shade_keeps_neutral_indexes_and_blackens_a_zero() {
        let color = [15, 20, 25, 255];
        assert_eq!(shade_toward_black(color, 127), color);
        assert_eq!(shade_toward_black(color, 254), color);
        assert_eq!(shade_toward_black(color, 0), [0, 0, 0, 255]);
        assert_eq!(shade_toward_black(color, 64), [7, 10, 12, 255]);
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
}
