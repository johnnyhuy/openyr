//! Cosmetic ground choices shared by the map and the radar. Gameplay
//! always reads terrain classes and ramps from the numbered template.

use crate::check_render_cancel;
use std::collections::{BTreeSet, HashMap};
use yr_assets::AssetFs;
use yr_formats::{IsoTile, TileSetIndex, TmpFile, TmpTile};

mod edges;

const OPTIONAL_BYTES: usize = 16 * 1024 * 1024;

pub struct TerrainArt {
    pub(super) templates: HashMap<u32, Vec<TmpFile>>,
    edges: HashMap<(u16, u16), u32>,
}

impl TerrainArt {
    /// Resolve each referenced number once. Read in numerical order so
    /// exhausting the optional art budget never depends on map traversal.
    pub fn load(
        fs: &AssetFs,
        index: &TileSetIndex,
        cells: &[IsoTile],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, String> {
        Self::load_with_budget(fs, index, cells, cancelled, OPTIONAL_BYTES)
    }

    fn load_with_budget(
        fs: &AssetFs,
        index: &TileSetIndex,
        cells: &[IsoTile],
        cancelled: &dyn Fn() -> bool,
        mut remaining: usize,
    ) -> Result<Self, String> {
        let mut ids = BTreeSet::new();
        for (i, cell) in cells.iter().enumerate() {
            if i.is_multiple_of(256) {
                check_render_cancel(cancelled)?;
            }
            ids.insert(cell.tile.unwrap_or(0));
        }
        let mut templates: HashMap<_, Vec<TmpFile>> = HashMap::with_capacity(ids.len());
        let changes = edges::changes(index, cells, cancelled)?;
        let extra: BTreeSet<_> = changes.keys().map(|&(_, to)| to).collect();
        // Finish all map references before spending the remaining budget on edges.
        for &id in ids.iter().chain(extra.difference(&ids)) {
            check_render_cancel(cancelled)?;
            let required = ids.contains(&id);
            let Some(name) = index.file_for(id) else {
                templates.insert(id, Vec::new());
                continue;
            };
            let Some(base) = fs.read(name).and_then(|data| {
                if required {
                    TmpFile::parse(data).ok()
                } else {
                    optional_file(data, 1, &mut remaining)
                        .filter(|tmp| tmp.cells_x == 1 && tmp.cells_y == 1)
                }
            }) else {
                if required {
                    templates.insert(id, Vec::new());
                }
                continue;
            };
            let choices = templates.entry(id).or_insert_with(|| vec![base]);
            let Some((stem, extension)) = name.rsplit_once('.') else {
                continue;
            };
            if remaining == 0 || !flat_ground(&choices[0]) {
                continue;
            }
            for letter in 'A'..='Z' {
                check_render_cancel(cancelled)?;
                let Some(data) = fs.read(&format!("{stem}{letter}.{extension}")) else {
                    continue;
                };
                let Some(other) = optional_file(data, choices[0].tiles.len(), &mut remaining)
                else {
                    continue;
                };
                if compatible(&choices[0], &other) {
                    choices.push(other);
                }
            }
        }
        let edges = edges::resolve(&templates, changes, cancelled)?;
        Ok(Self { templates, edges })
    }

    pub fn at(&self, cell: IsoTile) -> Option<(&TmpFile, &TmpTile)> {
        let id = self
            .edges
            .get(&(cell.x, cell.y))
            .copied()
            .or(cell.tile)
            .unwrap_or(0);
        let choices = self.templates.get(&id)?;
        let base = choices.first()?;
        let slot = match (choices.len(), base.cells_x, base.cells_y) {
            (4, 1, 3) => strip_choice(cell.x, strip_position(cell.y, cell.subtile)),
            (4, 3, 1) => strip_choice(strip_position(cell.x, cell.subtile), cell.y),
            _ => choice(cell.x, cell.y, choices.len()),
        };
        let tmp = choices.get(slot)?;
        Some((tmp, tmp.tiles.get(usize::from(cell.subtile))?.as_ref()?))
    }
}

// Charge the tile table as well as its payload. Repeated offsets must
// not expand a small file beyond the optional art budget.
fn optional_file(data: &[u8], cells: usize, remaining: &mut usize) -> Option<TmpFile> {
    let bytes = (cells * size_of::<Option<TmpTile>>()).checked_add(data.len())?;
    *remaining = remaining.checked_sub(bytes)?;
    TmpFile::parse_with_budget(data, data.len()).ok()
}

fn flat_ground(tmp: &TmpFile) -> bool {
    tmp.tiles
        .iter()
        .flatten()
        .all(|t| t.extra.is_none() && t.ramp_type == 0 && !t.damaged)
}

fn compatible(base: &TmpFile, other: &TmpFile) -> bool {
    same_layout(base, other)
        && base
            .tiles
            .iter()
            .flatten()
            .zip(other.tiles.iter().flatten())
            .all(|(a, b)| a.terrain_type == b.terrain_type)
}

fn same_layout(base: &TmpFile, other: &TmpFile) -> bool {
    base.tile_width == other.tile_width
        && base.tile_height == other.tile_height
        && base.cells_x == other.cells_x
        && base.cells_y == other.cells_y
        && flat_ground(other)
        && base
            .tiles
            .iter()
            .zip(&other.tiles)
            .all(|(a, b)| match (a, b) {
                (None, None) => true,
                (Some(a), Some(b)) => {
                    (a.x, a.y, a.height) == (b.x, b.y, b.height)
                        && a.depth == b.depth
                        && a.pixels
                            .iter()
                            .zip(&b.pixels)
                            .all(|(&a, &b)| (a == 0) == (b == 0))
                }
                _ => false,
            })
}

// The first cell uses its map position. The other two share the
// three-cell band containing the start, even on a staggered strip.
fn strip_position(axis: u16, subtile: u8) -> u16 {
    if subtile == 0 {
        axis
    } else {
        axis.saturating_sub(u16::from(subtile)) / 3
    }
}

fn strip_choice(x: u16, y: u16) -> usize {
    usize::from((x ^ y.wrapping_neg()) & 3)
}

fn choice(x: u16, y: u16, count: usize) -> usize {
    match count {
        0 | 1 => 0,
        2 => usize::from((x ^ y) & 1),
        4 => usize::from(1u16.wrapping_sub(x) & 3),
        _ => {
            // A local permutation of the 64 positions in an eight-cell
            // repeat. Odd multipliers and reversible shifts give each
            // of eight alternatives equal coverage without a random stream.
            // Offset the repeat by one screen column on the isometric grid.
            let x = x.wrapping_sub(1) & 7;
            let y = y.wrapping_add(1) & 7;
            let mut slot = x | (y << 3);
            slot = ((slot ^ (slot >> 3)) * 45) & 63;
            slot = ((slot ^ (slot >> 2)) * 29) & 63;
            usize::from(slot ^ (slot >> 3)) % count
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    pub(super) fn cell(x: u16, y: u16) -> IsoTile {
        IsoTile {
            x,
            y,
            tile: None,
            subtile: 0,
            level: 0,
        }
    }

    pub(super) fn diamond(colour: u8) -> Vec<u8> {
        let mut data: Vec<_> = [1u32, 1, 8, 4, 20]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        data.extend([0; 52]);
        data[61] = 13;
        data.extend([colour; 16]);
        data
    }

    #[test]
    fn ground_choice_repeats_in_world_coordinates_with_balanced_coverage() {
        for count in [1, 2, 3, 4, 8, 27] {
            let mut counts = vec![0; count];
            for y in 0..8 {
                for x in 0..8 {
                    let slot = choice(x, y, count);
                    counts[slot] += 1;
                    assert_eq!(choice(x + 8, y + 16, count), slot);
                    assert_eq!(choice(x + 65528, y + 65528, count), slot);
                }
            }
            assert!(counts
                .iter()
                .all(|n| (64 / count..=64usize.div_ceil(count)).contains(n)));
        }
        assert_eq!([0, 1, 2, 3].map(|x| choice(x, 8, 4)), [1, 0, 3, 2]);
        assert_eq!([0, 1, 2, 3].map(|x| choice(x, 3, 2)), [1, 0, 1, 0]);
    }

    #[test]
    fn ground_choice_uses_the_position_and_orientation_of_three_cell_strips() {
        let strip = |width, height| {
            let choices = (0..4)
                .map(|slot| {
                    let mut file = TmpFile::parse(&diamond(1 + slot)).unwrap();
                    file.cells_x = width;
                    file.cells_y = height;
                    file.tiles.resize(3, file.tiles[0].clone());
                    file
                })
                .collect();
            TerrainArt {
                templates: HashMap::from([(0, choices)]),
                edges: HashMap::new(),
            }
        };
        let across = strip(3, 1);
        let down = strip(1, 3);
        let slots = |art: &TerrainArt, x: u16, y: u16, dx: u16, dy: u16| {
            [0u16, 1, 2].map(|i| {
                let cell = IsoTile {
                    subtile: i as u8,
                    ..cell(x + i * dx, y + i * dy)
                };
                art.at(cell).unwrap().1.pixels[0] - 1
            })
        };
        // Move the start of a strip through all three possible offsets.
        for (start, expected) in [(6, [2, 2, 2]), (7, [1, 2, 2]), (8, [0, 2, 2])] {
            assert_eq!(slots(&down, 4, start, 0, 1), expected);
        }
        for (start, expected) in [(6, [2, 2, 2]), (7, [3, 2, 2]), (8, [0, 2, 2])] {
            assert_eq!(slots(&across, start, 4, 1, 0), expected);
        }
        assert_eq!(slots(&down, 3, 10, 0, 1), [1, 2, 2]);
        assert_eq!(slots(&across, 10, 3, 1, 0), [3, 2, 2]);
        // An incomplete strip at the map edge must not underflow.
        assert_eq!(slots(&across, 0, 0, 0, 0), [0, 0, 0]);
        assert!(across
            .at(IsoTile {
                subtile: 3,
                ..cell(0, 0)
            })
            .is_none());
    }

    #[test]
    fn ground_choice_skips_bad_letters_without_substituting_for_a_missing_base() {
        let index = TileSetIndex {
            files: vec!["TEST01.TEM".into(), "TEST02.TEM".into()],
            ..Default::default()
        };
        let mut files = vec![
            ("TEST01.TEM".into(), diamond(1)),
            ("TEST01A.TEM".into(), vec![0; 11]),
            ("TEST01Z.TEM".into(), diamond(9)),
            ("TEST02A.TEM".into(), diamond(3)),
        ];
        // Position, height, terrain class, slope, damage, holes and absent cells.
        for (suffix, at, value) in [
            ('C', 20, 1),
            ('D', 60, 1),
            ('E', 61, 3),
            ('F', 62, 1),
            ('G', 56, 4),
            ('H', 72, 0),
            ('I', 16, 0),
        ] {
            let mut bad = diamond(2);
            bad[at] = value;
            files.push((format!("TEST01{suffix}.TEM"), bad));
        }
        let fs = AssetFs::from_files(files);
        let cells = [
            cell(2, 2),
            cell(3, 2),
            IsoTile {
                tile: Some(1),
                ..cell(4, 2)
            },
        ];
        let checks = Cell::new(0);
        assert!(TerrainArt::load(&fs, &index, &cells, &|| {
            checks.set(checks.get() + 1);
            checks.get() == 10
        })
        .is_err());
        let art = TerrainArt::load(&fs, &index, &cells, &|| false).unwrap();
        assert_eq!(art.templates[&0].len(), 2);
        assert_eq!(art.at(cells[0]).unwrap().1.pixels, [1; 16]);
        assert_eq!(art.at(cells[1]).unwrap().1.pixels, [9; 16]);
        assert!(art.at(cells[2]).is_none());
        assert!(art
            .at(IsoTile {
                subtile: 1,
                ..cells[0]
            })
            .is_none());
    }

    #[test]
    fn ground_choice_budget_keeps_the_base_and_is_independent_of_visit_order() {
        let mut index = TileSetIndex::default();
        let mut files = Vec::new();
        for n in 1..=2 {
            let stem = format!("GROUND{n:02}");
            index.files.push(format!("{stem}.TEM"));
            files.push((format!("{stem}.TEM"), diamond(1)));
            files.push((format!("{stem}A.TEM"), diamond(2)));
        }
        let fs = AssetFs::from_files(files);
        let a = cell(2, 3);
        let b = IsoTile {
            tile: Some(1),
            ..cell(4, 3)
        };
        let budget = diamond(1).len() + size_of::<Option<TmpTile>>();
        for order in [[a, b], [b, a]] {
            let art = TerrainArt::load_with_budget(&fs, &index, &order, &|| false, budget).unwrap();
            assert_eq!(art.at(a).unwrap().1.pixels, [2; 16]);
            assert_eq!(art.at(b).unwrap().1.pixels, [1; 16]);
        }
    }

    #[test]
    fn ground_choice_rejects_a_mismatched_shape_or_depth_on_another_subtile() {
        let mut base = TmpFile::parse(&diamond(1)).unwrap();
        base.cells_x = 2;
        base.tiles.push(base.tiles[0].clone());
        let mut other = base.clone();
        other.tiles[0].as_mut().unwrap().pixels.fill(2);
        assert!(compatible(&base, &other));
        other.cells_x = 1;
        other.cells_y = 2;
        assert!(!compatible(&base, &other));
        other.cells_x = 2;
        other.cells_y = 1;
        other.tiles[1].as_mut().unwrap().depth = Some(vec![1; 16]);
        assert!(!compatible(&base, &other));
    }
}

#[cfg(test)]
mod edge_tests;
