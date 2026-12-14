//! Theater tile-set index: maps a map cell's global tile number to the TMP
//! template file that supplies its artwork.
//!
//! The theater INI (`temperatmd.ini`, `snowmd.ini`, ...) lists
//! `[TileSet0000]`, `[TileSet0001]`, ... in order, stopping at the first
//! missing number. Each set names a `FileName` base and a `TilesInSet`
//! count; its files are `<base>01`, `<base>02`, ... with the theater's tile
//! extension. Global tile numbers are assigned cumulatively in that order:
//! tile 0 is the first file of the first set. Evidence (retail temperate
//! totals match the largest tile used by temperate maps exactly):
//! `docs/formats/map.md`.

use crate::ini::IniFile;
use std::ops::Range;

const MAX_FILES: usize = 65_536;
const MAX_STORAGE_BYTES: usize = 16 * 1024 * 1024;
const CANCEL_BATCH: usize = 256;
pub const EXPANSION_CANCELLED: &str = "theater tile index expansion cancelled";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileSetError {
    Cancelled,
    InvalidCount,
    TooManyFiles,
    TooMuchStorage,
    Allocation,
}

impl std::fmt::Display for TileSetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Cancelled => EXPANSION_CANCELLED,
            Self::InvalidCount => "invalid theater TilesInSet count",
            Self::TooManyFiles => "theater tile index exceeds 65536 filenames",
            Self::TooMuchStorage => "theater tile index exceeds 16 MiB storage budget",
            Self::Allocation => "cannot allocate bounded theater tile index",
        })
    }
}

impl std::error::Error for TileSetError {}

/// A single fill and its sixteen edge templates, in global tile numbers.
/// Decorative neighbours can join a surface without changing their artwork.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroundTransition {
    pub fill: u32,
    pub edges: Range<u32>,
    pub joins: Range<u32>,
}

fn ground_transitions(ini: &IniFile, sets: &[Range<u32>]) -> Vec<GroundTransition> {
    let Some(general) = ini.section("General") else {
        return Vec::new();
    };
    let range = |key: &str| {
        let id = general.get(key)?.trim().parse::<usize>().ok()?;
        sets.get(id).cloned()
    };
    ["Rough", "Sand", "Green", "Pave"]
        .into_iter()
        .filter_map(|name| {
            let fill = range(&format!("{name}Tile"))?;
            let edges = range(&format!("ClearTo{name}Lat"))?;
            if fill.len() != 1 || edges.len() != 16 || fill.start == 0 || edges.start == 0 {
                return None;
            }
            let joins = if name == "Pave" {
                range("MiscPaveTile")
                    .filter(|set| set.start != 0)
                    .unwrap_or_default()
            } else {
                0..0
            };
            Some(GroundTransition {
                fill: fill.start,
                edges,
                joins,
            })
        })
        .collect()
}

/// Ordered tile template filenames; `files[tile]` is tile `tile`'s template.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TileSetIndex {
    pub files: Vec<String>,
    pub transitions: Vec<GroundTransition>,
}

impl TileSetIndex {
    /// Build the index from a theater INI. `extension` is the theater's tile
    /// extension without a dot (e.g. `"TEM"`). Sets with `TilesInSet = 0`
    /// (retired sets kept for old-map conversion) occupy no tile numbers.
    pub fn parse(ini: &IniFile, extension: &str) -> Result<TileSetIndex, TileSetError> {
        Self::parse_with_cancel(ini, extension, &|| false)
    }

    /// Check cancellation while walking sets and expanding filename batches.
    /// A cancelled parse returns no index.
    pub fn parse_with_cancel(
        ini: &IniFile,
        extension: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, TileSetError> {
        let check_batch = |index: usize| {
            if (index + 1).is_multiple_of(CANCEL_BATCH) && cancelled() {
                return Err(TileSetError::Cancelled);
            }
            Ok(())
        };
        let mut files = Vec::new();
        let mut sets = Vec::new();
        let mut storage = 0usize;
        let extension = extension.to_ascii_uppercase();
        for n in 0..10000 {
            let Some(sec) = ini.section(&format!("TileSet{n:04}")) else {
                break;
            };
            check_batch(n)?;
            sets.push(0..0);
            let Some(base) = sec.get("FileName") else {
                continue;
            };
            let count = sec.get("TilesInSet").map_or(Ok(0), |v| {
                // URBANNMD.INI writes a letter o for this retired rubble set.
                // It has no templates and consumes no tile numbers (docs/formats/map.md).
                if extension == "UBN"
                    && n == 105
                    && base.trim().eq_ignore_ascii_case("STDMRB")
                    && sec.get_bool("AllowToPlace") == Some(false)
                    && v.trim() == "o"
                {
                    return Ok(0);
                }
                v.trim()
                    .parse::<u32>()
                    .map_err(|_| TileSetError::InvalidCount)
            })?;
            let count = usize::try_from(count).map_err(|_| TileSetError::TooManyFiles)?;
            files
                .len()
                .checked_add(count)
                .filter(|&total| total <= MAX_FILES)
                .ok_or(TileSetError::TooManyFiles)?;
            if count == 0 {
                continue;
            }
            sets[n] = files.len() as u32..(files.len() + count) as u32;
            let base = base.trim().to_ascii_uppercase();
            // Budget filename bytes and String entries before any expansion.
            let per_file = base
                .len()
                .checked_add(extension.len())
                .and_then(|n| n.checked_add(1 + count.to_string().len().max(2)))
                .and_then(|n| n.checked_add(std::mem::size_of::<String>()))
                .ok_or(TileSetError::TooMuchStorage)?;
            storage = count
                .checked_mul(per_file)
                .and_then(|n| storage.checked_add(n))
                .filter(|&n| n <= MAX_STORAGE_BYTES)
                .ok_or(TileSetError::TooMuchStorage)?;
            files
                .try_reserve_exact(count)
                .map_err(|_| TileSetError::Allocation)?;
            for i in 1..=count {
                check_batch(files.len())?;
                files.push(format!("{base}{i:02}.{extension}"));
            }
        }
        Ok(TileSetIndex {
            files,
            transitions: ground_transitions(ini, &sets),
        })
    }

    pub fn file_for(&self, tile: u32) -> Option<&str> {
        self.files.get(tile as usize).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ground_transitions_resolve_set_numbers_and_ignore_incomplete_pairs() {
        let input = "[General]\nPaveTile=5\nClearToPaveLat=3\nMiscPaveTile=4\n\
                     [TileSet0000]\nFileName=Blank\nTilesInSet=2\n\
                     [TileSet0001]\nFileName=Old\nTilesInSet=0\n\
                     [TileSet0002]\nTilesInSet=200\n\
                     [TileSet0003]\nFileName=Edge\nTilesInSet=16\n\
                     [TileSet0004]\nFileName=Trim\nTilesInSet=3\n\
                     [TileSet0005]\nFileName=Fill\nTilesInSet=1\n";
        let parse = |s: &str| TileSetIndex::parse(&IniFile::parse(s), "tem").unwrap();
        let index = parse(input);
        assert_eq!(
            index.transitions,
            [GroundTransition {
                fill: 21,
                edges: 2..18,
                joins: 18..21
            }]
        );
        assert_eq!(index.file_for(21), Some("FILL01.TEM"));
        for bad in ["-1", "0", "4", "18446744073709551616"] {
            assert!(
                parse(&input.replace("PaveTile=5", &format!("PaveTile={bad}")))
                    .transitions
                    .is_empty()
            );
        }
        assert!(parse(&input.replace("InSet=16", "InSet=15"))
            .transitions
            .is_empty());
    }

    #[test]
    fn cumulative_numbering_skips_empty_sets() {
        let ini = IniFile::parse(
            "[TileSet0000]\nFileName=Clear\nTilesInSet=1\n\
             [TileSet0001]\nFileName=blank\nTilesInSet=0\n\
             [TileSet0002]\nFileName=cliff\nTilesInSet=2\n",
        );
        let idx = TileSetIndex::parse(&ini, "tem").unwrap();
        assert_eq!(idx.files, ["CLEAR01.TEM", "CLIFF01.TEM", "CLIFF02.TEM"]);
        assert_eq!(idx.file_for(2), Some("CLIFF02.TEM"));
        assert_eq!(idx.file_for(3), None);
    }

    #[test]
    fn cancellation_checks_empty_sets_and_cumulative_filename_batches() {
        use std::{cell::Cell, fmt::Write as _};

        let mut text = String::new();
        for n in 0..CANCEL_BATCH {
            writeln!(text, "[TileSet{n:04}]\nFileName=Unused\nTilesInSet=0").unwrap();
        }
        let empty_sets = IniFile::parse(&text);
        assert_eq!(
            TileSetIndex::parse_with_cancel(&empty_sets, "tem", &|| true),
            Err(TileSetError::Cancelled)
        );
        assert!(TileSetIndex::parse(&empty_sets, "tem")
            .unwrap()
            .files
            .is_empty());
        println!("The empty-set walk stopped at its first checkpoint.");

        let files = IniFile::parse(
            "[TileSet0000]\nFileName=Clear\nTilesInSet=255\n\
             [TileSet0001]\nFileName=Slope\nTilesInSet=257\n",
        );
        let checks = Cell::new(0);
        let stop = || {
            checks.set(checks.get() + 1);
            true
        };
        assert_eq!(
            TileSetIndex::parse_with_cancel(&files, "tem", &stop),
            Err(TileSetError::Cancelled)
        );
        assert_eq!(checks.get(), 1);
        checks.set(0);
        let retry = TileSetIndex::parse_with_cancel(&files, "tem", &|| {
            checks.set(checks.get() + 1);
            false
        })
        .unwrap();
        assert_eq!(checks.get(), 2);
        assert_eq!(retry, TileSetIndex::parse(&files, "tem").unwrap());
        assert_eq!(retry.file_for(254), Some("CLEAR255.TEM"));
        assert_eq!(retry.file_for(255), Some("SLOPE01.TEM"));
        assert_eq!(retry.file_for(511), Some("SLOPE257.TEM"));
        println!("Filename expansion stopped across a set boundary. The retry kept all 512 names and indexes.");
    }

    #[test]
    fn retired_new_urban_rubble_preserves_adjacent_ids_only_for_the_known_typo() {
        use std::fmt::Write as _;
        let mut text = String::new();
        for n in 0..104 {
            writeln!(text, "[TileSet{n:04}]\nTilesInSet=0").unwrap();
        }
        text.push_str(
            "[TileSet0104]\nFileName=Before\nTilesInSet=1\n\
             [TileSet0105]\nFileName=stdmrb\nTilesInSet=o\nAllowToPlace=no\n\
             [TileSet0106]\nFileName=After\nTilesInSet=1\n",
        );
        let parse = |input: &str, extension| TileSetIndex::parse(&IniFile::parse(input), extension);
        assert_eq!(
            parse(&text, "ubn").unwrap().files,
            ["BEFORE01.UBN", "AFTER01.UBN"]
        );
        assert_eq!(parse(&text, "TEM"), Err(TileSetError::InvalidCount));
        for malformed in [
            text.replace("stdmrb", "Other"),
            text.replace("=no", "=yes"),
            text.replace("=o", "=oops"),
        ] {
            assert_eq!(parse(&malformed, "UBN"), Err(TileSetError::InvalidCount));
        }
    }

    #[test]
    fn stops_at_first_missing_set() {
        let ini = IniFile::parse("[TileSet0001]\nFileName=cliff\nTilesInSet=2\n");
        assert!(TileSetIndex::parse(&ini, "TEM").unwrap().files.is_empty());
    }
}

#[cfg(test)]
mod budget_tests {
    use super::*;

    #[test]
    fn tileset_budget_rejects_hostile_and_malformed_counts_before_expansion() {
        for count in ["4294967295", "65537"] {
            let ini = IniFile::parse(&format!(
                "[TileSet0000]\nFileName=Clear\nTilesInSet={count}\n"
            ));
            assert_eq!(
                TileSetIndex::parse(&ini, "TEM"),
                Err(TileSetError::TooManyFiles)
            );
        }
        for count in ["4294967296", "-1", "not-a-count", "1.5", ""] {
            let ini = IniFile::parse(&format!(
                "[TileSet0000]\nFileName=Clear\nTilesInSet={count}\n"
            ));
            assert_eq!(
                TileSetIndex::parse(&ini, "TEM"),
                Err(TileSetError::InvalidCount)
            );
        }
        let ini = IniFile::parse("[TileSet0000]\nFileName=A\nTilesInSet=32768\n[TileSet0001]\nFileName=B\nTilesInSet=32769\n");
        assert_eq!(
            TileSetIndex::parse(&ini, "TEM"),
            Err(TileSetError::TooManyFiles)
        );
        println!(
            "Huge, aggregate and malformed tile counts return errors before oversized expansion."
        );
    }

    #[test]
    fn tileset_budget_bounds_long_prefix_expansion_and_cumulative_storage() {
        let base = "X".repeat(1024 * 1024);
        let ini = IniFile::parse(&format!("[TileSet0000]\nFileName={base}\nTilesInSet=20\n"));
        assert_eq!(
            TileSetIndex::parse(&ini, "TEM"),
            Err(TileSetError::TooMuchStorage)
        );
        let base = "Y".repeat(1024);
        let ini = IniFile::parse(&format!("[TileSet0000]\nFileName={base}\nTilesInSet=8000\n[TileSet0001]\nFileName={base}\nTilesInSet=8000\n"));
        assert_eq!(
            TileSetIndex::parse(&ini, "TEM"),
            Err(TileSetError::TooMuchStorage)
        );
        println!("Long-prefix and aggregate filename storage exceed the bounded 16 MiB budget and are rejected.");
    }

    #[test]
    fn tileset_budget_accepts_the_count_boundary_and_preserves_numbering() {
        let ini = IniFile::parse(&format!(
            "[TileSet0000]\nFileName=Clear\nTilesInSet={MAX_FILES}\n"
        ));
        let index = TileSetIndex::parse(&ini, "tem").unwrap();
        assert_eq!(index.files.len(), MAX_FILES);
        assert_eq!(index.file_for(0), Some("CLEAR01.TEM"));
        assert_eq!(index.file_for(99), Some("CLEAR100.TEM"));
        assert_eq!(index.file_for(65535), Some("CLEAR65536.TEM"));
        assert_eq!(index.file_for(65536), None);
        println!(
            "Accepted 65536 short template names without truncating or shifting tile indexes."
        );
    }
}
