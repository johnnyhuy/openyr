//! Virtual file system over a Yuri's Revenge install.
//!
//! Mounts the game's MIX archives in the engine's lookup order, including
//! archives nested inside other archives, and resolves a filename to the
//! first archive that holds it, as the engine does. Order and evidence:
//! `docs/formats/vfs.md`.
//!
//! Top-level files are memory-mapped (the retail install is over 1 GB), so
//! reads return slices borrowed from the `AssetFs`.

use memmap2::Mmap;
use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use yr_formats::{mix_id, mix_id_td, IniFile, MixArchive, MixVersion};

mod addons;

pub const LOOSE_SCAN_CANCELLED: &str = "Loose asset scan cancelled";
pub const ADDON_LOAD_CANCELLED: &str = "Add-on loading cancelled";
pub const BASE_MOUNT_CANCELLED: &str = "Base archive mounting cancelled";
pub const THEATER_MOUNT_CANCELLED: &str = "Theater archive mounting cancelled";
const MAX_MAP_SOURCE_BYTES: u64 = 64 * 1024 * 1024;

/// YR 1.001 base lookup order after loose files, first match wins.
/// `EXPANDMD##`, `ECACHE*` and `ELOCAL*` are expanded at their positions.
const BASE_ORDER: &[&str] = &[
    "LANGMD.MIX",
    "LANGUAGE.MIX",
    "<EXPANDMD>",
    "RA2MD.MIX",
    "RA2.MIX",
    "CACHEMD.MIX",
    "CACHE.MIX",
    "LOCALMD.MIX",
    "LOCAL.MIX",
    "AUDIOMD.MIX",
    "<ECACHE>",
    "<ELOCAL>",
    "CONQMD.MIX",
    "GENERMD.MIX",
    "GENERIC.MIX",
    "ISOGENMD.MIX",
    "ISOGEN.MIX",
    "CONQUER.MIX",
    "CAMEOMD.MIX",
    "CAMEO.MIX",
    "MAPSMD03.MIX",
    "MULTIMD.MIX",
    "THEMEMD.MIX",
    "MOVMD03.MIX",
    // Not in ModEnc's table but present in retail and needed for their
    // contents (RA2 sound bank, neutral/civilian art, loading screens).
    "AUDIO.MIX",
    "NTRLMD.MIX",
    "NEUTRAL.MIX",
    "LOADMD.MIX",
    "LOAD.MIX",
];

/// Map theaters. Each mounts its archives (when present) after the base set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theater {
    Temperate,
    Snow,
    Urban,
    Desert,
    Lunar,
    NewUrban,
}

impl Theater {
    pub const ALL: [Theater; 6] = [
        Theater::Temperate,
        Theater::Snow,
        Theater::Urban,
        Theater::Desert,
        Theater::Lunar,
        Theater::NewUrban,
    ];

    /// Candidate archives in lookup order: YR tile set, RA2 tile set, theater
    /// art (YR, RA2) and the small per-theater archive. Missing ones are
    /// skipped (e.g. retail has no TEMPERATMD.MIX).
    pub fn archives(self) -> &'static [&'static str] {
        match self {
            Theater::Temperate => &[
                "ISOTEMMD.MIX",
                "ISOTEMP.MIX",
                "TEMPERATMD.MIX",
                "TEMPERAT.MIX",
                "TEM.MIX",
            ],
            Theater::Snow => &[
                "ISOSNOMD.MIX",
                "ISOSNOW.MIX",
                "SNOWMD.MIX",
                "SNOW.MIX",
                "SNO.MIX",
            ],
            Theater::Urban => &[
                "ISOURBMD.MIX",
                "ISOURB.MIX",
                "URBANMD.MIX",
                "URBAN.MIX",
                "URB.MIX",
            ],
            Theater::Desert => &[
                "ISODESMD.MIX",
                "ISODES.MIX",
                "DESERTMD.MIX",
                "DESERT.MIX",
                "DES.MIX",
            ],
            Theater::Lunar => &[
                "ISOLUNMD.MIX",
                "ISOLUN.MIX",
                "LUNARMD.MIX",
                "LUNAR.MIX",
                "LUN.MIX",
            ],
            Theater::NewUrban => &[
                "ISOUBNMD.MIX",
                "ISOUBN.MIX",
                "URBANNMD.MIX",
                "URBANN.MIX",
                "UBN.MIX",
            ],
        }
    }

    /// Tile-set INI candidates in lookup order (YR `*md.ini` first).
    pub fn tileset_inis(self) -> &'static [&'static str] {
        match self {
            Theater::Temperate => &["TEMPERATMD.INI", "TEMPERAT.INI"],
            Theater::Snow => &["SNOWMD.INI", "SNOW.INI"],
            Theater::Urban => &["URBANMD.INI", "URBAN.INI"],
            Theater::Desert => &["DESERTMD.INI", "DESERT.INI"],
            Theater::Lunar => &["LUNARMD.INI", "LUNAR.INI"],
            Theater::NewUrban => &["URBANNMD.INI", "URBAN.INI"],
        }
    }

    /// Terrain palette (`ISO*.PAL`) for this theater.
    pub fn palette(self) -> &'static str {
        match self {
            Theater::Temperate => "ISOTEM.PAL",
            Theater::Snow => "ISOSNO.PAL",
            Theater::Urban => "ISOURB.PAL",
            Theater::Desert => "ISODES.PAL",
            Theater::Lunar => "ISOLUN.PAL",
            Theater::NewUrban => "ISOUBN.PAL",
        }
    }

    /// Letter substituted as the second character of `NewTheater=yes`
    /// art filenames (e.g. `GACNST` -> `GTCNST.SHP` in temperate), with
    /// `G` (generic, in GENERIC.MIX) as the engine's fallback.
    pub fn art_letter(self) -> char {
        match self {
            Theater::Temperate => 'T',
            Theater::Snow => 'A',
            Theater::Urban => 'U',
            Theater::Desert => 'D',
            Theater::Lunar => 'L',
            Theater::NewUrban => 'N',
        }
    }

    /// Theater object palette (`TEMPERAT.PAL` etc.). Ore/gem overlay SHPs
    /// index into this one; under the `ISO*.PAL` they decode as noise.
    pub fn theater_palette(self) -> &'static str {
        match self {
            Theater::Temperate => "TEMPERAT.PAL",
            Theater::Snow => "SNOW.PAL",
            Theater::Urban => "URBAN.PAL",
            Theater::Desert => "DESERT.PAL",
            Theater::Lunar => "LUNAR.PAL",
            Theater::NewUrban => "URBANN.PAL",
        }
    }

    /// Unit palette (`UNIT*.PAL`) for this theater.
    pub fn unit_palette(self) -> &'static str {
        match self {
            Theater::Temperate => "UNITTEM.PAL",
            Theater::Snow => "UNITSNO.PAL",
            Theater::Urban => "UNITURB.PAL",
            Theater::Desert => "UNITDES.PAL",
            Theater::Lunar => "UNITLUN.PAL",
            Theater::NewUrban => "UNITUBN.PAL",
        }
    }

    /// Tile template file extension (without dot) for this theater.
    pub fn tile_extension(self) -> &'static str {
        match self {
            Theater::Temperate => "TEM",
            Theater::Snow => "SNO",
            Theater::Urban => "URB",
            Theater::Desert => "DES",
            Theater::Lunar => "LUN",
            Theater::NewUrban => "UBN",
        }
    }

    /// Theater name as written in map files (`[Map] Theater=`).
    pub fn from_map_name(name: &str) -> Option<Theater> {
        match name.trim().to_ascii_uppercase().as_str() {
            "TEMPERATE" => Some(Theater::Temperate),
            "SNOW" => Some(Theater::Snow),
            "URBAN" => Some(Theater::Urban),
            "DESERT" => Some(Theater::Desert),
            "LUNAR" => Some(Theater::Lunar),
            "NEWURBAN" => Some(Theater::NewUrban),
            _ => None,
        }
    }
}

enum Backing {
    Mapped(Mmap),
    Owned(Vec<u8>),
}

impl std::ops::Deref for Backing {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            Backing::Mapped(m) => m,
            Backing::Owned(v) => v,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Base,
    Theater,
}

struct Mount {
    /// Path-like provenance, e.g. `RA2MD.MIX/CACHEMD.MIX`.
    label: String,
    root: usize,
    classic: bool,
    /// Entry ID -> absolute byte range within `roots[root]`.
    index: HashMap<u32, (usize, usize)>,
    group: Group,
}

/// Where a file resolved from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    /// `"<loose>"` for game-directory files, an add-on asset directory, or the archive path.
    pub source: String,
    pub size: usize,
}

pub struct AssetFs {
    roots: Vec<Backing>,
    /// Uppercase filename -> root index, for loose files in the game dir.
    loose: HashMap<String, usize>,
    addon_assets: HashMap<String, addons::AddonAsset>,
    addon_ini: HashMap<String, IniFile>,
    mounts: Vec<Mount>,
    theater: Option<Theater>,
}

impl AssetFs {
    /// Open a game directory, its add-on packs and its base archive cascade.
    /// Keep mapped files unmodified for the lifetime of the asset filesystem.
    pub fn open(dir: &Path) -> io::Result<AssetFs> {
        Self::open_with_cancel(dir, &|| false)
    }

    /// Open the namespace with cancellation checks during scans and base mounts.
    /// A cancelled open returns no asset filesystem.
    pub fn open_with_cancel(dir: &Path, cancelled: &dyn Fn() -> bool) -> io::Result<Self> {
        let mut fs = AssetFs {
            roots: Vec::new(),
            loose: HashMap::new(),
            addon_assets: HashMap::new(),
            addon_ini: HashMap::new(),
            mounts: Vec::new(),
            theater: None,
        };
        for (index, entry) in std::fs::read_dir(dir)?.enumerate() {
            if (index + 1).is_multiple_of(64) && cancelled() {
                return Err(io::Error::other(LOOSE_SCAN_CANCELLED));
            }
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_ascii_uppercase();
            let Some(map) = map_nonempty_file(&entry.path())? else {
                continue;
            };
            if fs.loose.contains_key(&name) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "ambiguous loose filename {name:?}: multiple nonempty regular files normalize to the same lookup name"
                    ),
                ));
            }
            fs.roots.push(Backing::Mapped(map));
            fs.loose.insert(name, fs.roots.len() - 1);
        }
        fs.load_addons(dir, cancelled)?;
        fs.mount_base(cancelled)?;
        Ok(fs)
    }

    /// Build from explicitly ordered in-memory loose files (tests, tools).
    /// Later entries replace earlier case-insensitive names in this helper.
    pub fn from_files(files: Vec<(String, Vec<u8>)>) -> AssetFs {
        let mut fs = AssetFs {
            roots: Vec::new(),
            loose: HashMap::new(),
            addon_assets: HashMap::new(),
            addon_ini: HashMap::new(),
            mounts: Vec::new(),
            theater: None,
        };
        for (name, data) in files {
            fs.roots.push(Backing::Owned(data));
            fs.loose
                .insert(name.to_ascii_uppercase(), fs.roots.len() - 1);
        }
        fs.mount_base(&|| false)
            .expect("mounting without cancellation cannot be cancelled");
        fs
    }

    fn mount_base(&mut self, cancelled: &dyn Fn() -> bool) -> io::Result<()> {
        let mut loose: Vec<String> = self.loose.keys().cloned().collect();
        loose.sort();
        for &name in BASE_ORDER {
            match name {
                // Higher numbers load first (ModEnc).
                "<EXPANDMD>" => {
                    for n in (0..100).rev() {
                        self.mount(&format!("EXPANDMD{n:02}.MIX"), Group::Base, cancelled)?;
                    }
                }
                // Alphabetical ascending as listed by the file system (ModEnc).
                "<ECACHE>" | "<ELOCAL>" => {
                    let prefix = &name[1..name.len() - 1];
                    for file in loose
                        .iter()
                        .filter(|f| f.starts_with(prefix) && f.ends_with(".MIX"))
                    {
                        self.mount(file, Group::Base, cancelled)?;
                    }
                }
                name => {
                    self.mount(name, Group::Base, cancelled)?;
                }
            }
        }
        Ok(())
    }

    /// Switch the theater: unmount the previous theater's archives and mount
    /// this one's after the base set.
    pub fn set_theater(&mut self, theater: Theater) {
        self.set_theater_with_cancel(theater, &|| false)
            .expect("mounting without cancellation cannot be cancelled");
    }

    /// Switch theaters with cancellation checks during archive mounting.
    /// Cancellation restores the previous theater and its lookup order.
    pub fn set_theater_with_cancel(
        &mut self,
        theater: Theater,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let base_end = self.mounts.partition_point(|m| m.group == Group::Base);
        let previous = self.mounts.split_off(base_end);
        for name in theater.archives() {
            if let Err(error) = self.mount(name, Group::Theater, cancelled) {
                self.mounts.truncate(base_end);
                self.mounts.extend(previous);
                return Err(error);
            }
        }
        self.theater = Some(theater);
        Ok(())
    }

    pub fn theater(&self) -> Option<Theater> {
        self.theater
    }

    /// Mount labels in lookup order (after loose files).
    pub fn mounts(&self) -> impl Iterator<Item = &str> {
        self.mounts.iter().map(|m| m.label.as_str())
    }

    /// Read a file by name, searching loose files, add-on assets and then mounts.
    pub fn read(&self, name: &str) -> Option<&[u8]> {
        self.find(name)
            .map(|(root, start, len, _)| &self.roots[root][start..start + len])
    }

    /// Read from the same namespace as an install opened before theater selection.
    pub fn read_base(&self, name: &str) -> Option<&[u8]> {
        let base_end = self.mounts.partition_point(|m| m.group == Group::Base);
        self.find_in(name, &self.mounts[..base_end])
            .map(|(root, start, len, _)| &self.roots[root][start..start + len])
    }

    /// Parse the base INI and apply any add-on patches in pack order.
    pub fn read_ini(&self, name: &str) -> Option<IniFile> {
        self.read_ini_with_cancel(name, &|| false)
            .expect("INI parsing without cancellation cannot be cancelled")
    }

    /// Return the ordered pack patches for an INI, merged without its base.
    pub fn addon_ini_patch(&self, name: &str) -> Option<&IniFile> {
        self.addon_ini.get(&name.to_ascii_uppercase())
    }

    /// Parse `name` and merge its patches with cancellation checks.
    /// Cancellation returns no file. An absent name is `Ok(None)`.
    pub fn read_ini_with_cancel(
        &self,
        name: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<IniFile>, String> {
        let Some(bytes) = self.read(name) else {
            return Ok(None);
        };
        let mut ini = IniFile::parse_with_cancel(&String::from_utf8_lossy(bytes), cancelled)
            .map_err(|error| error.to_string())?;
        if let Some(patch) = self.addon_ini_patch(name) {
            if cancelled() {
                return Err("INI parsing cancelled".into());
            }
            ini = ini
                .merge_with_cancel(patch, cancelled)
                .map_err(|error| error.to_string())?;
        }
        Ok(Some(ini))
    }

    /// A match map can name an installed asset or a file outside the install.
    pub fn read_map(&self, name: &str) -> Result<Cow<'_, [u8]>, String> {
        self.read_map_with_cancel(name, &|| false)
    }

    /// Check the source budget and cancel between external map reads.
    /// Installed assets stay borrowed.
    pub fn read_map_with_cancel(
        &self,
        name: &str,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Cow<'_, [u8]>, String> {
        let result = match self.read(name) {
            Some(data) if data.len() as u64 > MAX_MAP_SOURCE_BYTES => Err(map_source_too_large()),
            Some(data) => Ok(Cow::Borrowed(data)),
            None => read_external_map(Path::new(name), cancelled).map(Cow::Owned),
        };
        result.map_err(|error| format!("{name}: {error}"))
    }

    /// Read a loose file from the game directory or an add-on asset directory.
    /// Side-specific loaders can then consult their own isolated namespace.
    pub fn read_loose(&self, name: &str) -> Option<&[u8]> {
        let (root, _) = self.find_loose(&name.to_ascii_uppercase())?;
        Some(&self.roots[root])
    }

    /// Where `name` resolves from, without reading it.
    pub fn locate(&self, name: &str) -> Option<Location> {
        self.find(name)
            .map(|(_, _, size, source)| Location { source, size })
    }

    fn find(&self, name: &str) -> Option<(usize, usize, usize, String)> {
        self.find_in(name, &self.mounts)
    }

    fn find_in(&self, name: &str, mounts: &[Mount]) -> Option<(usize, usize, usize, String)> {
        let upper = name.to_ascii_uppercase();
        if let Some((root, source)) = self.find_loose(&upper) {
            return Some((root, 0, self.roots[root].len(), source.into()));
        }
        let crc = mix_id(name);
        let td = mix_id_td(name);
        mounts.iter().find_map(|m| {
            let hit = m
                .index
                .get(&crc)
                .or_else(|| m.classic.then(|| m.index.get(&td)).flatten());
            hit.map(|&(start, len)| (m.root, start, len, m.label.clone()))
        })
    }

    fn find_loose(&self, upper: &str) -> Option<(usize, &str)> {
        if let Some(&root) = self.loose.get(upper) {
            return Some((root, "<loose>"));
        }
        let addon = self.addon_assets.get(upper)?;
        Some((addon.root, &addon.source))
    }

    /// Mount `name` (resolved through the current cascade) when it is a MIX.
    fn mount(&mut self, name: &str, group: Group, cancelled: &dyn Fn() -> bool) -> io::Result<()> {
        let check_cancel = || {
            if cancelled() {
                return Err(io::Error::other(match group {
                    Group::Base => BASE_MOUNT_CANCELLED,
                    Group::Theater => THEATER_MOUNT_CANCELLED,
                }));
            }
            Ok(())
        };
        let upper = name.to_ascii_uppercase();
        if self
            .mounts
            .iter()
            .any(|m| m.label.rsplit('/').next() == Some(upper.as_str()))
        {
            return Ok(());
        }
        let Some((root, start, len, source)) = self.find(name) else {
            return Ok(());
        };
        check_cancel()?;
        let bytes = &self.roots[root][start..start + len];
        let Ok(mix) = MixArchive::parse(bytes) else {
            return Ok(());
        };
        let mut index = HashMap::with_capacity(mix.entries().len());
        for (position, entry) in mix.entries().iter().enumerate() {
            if (position + 1).is_multiple_of(256) {
                check_cancel()?;
            }
            index
                .entry(entry.id)
                .or_insert((entry.offset, entry.size as usize));
        }
        // Match direct MIX lookup by retaining the first record for each ID
        // before dropping ranges that fall outside this archive's body.
        index.retain(|_, (offset, size)| {
            let fits = mix.entry_range(*offset, *size).is_some();
            if fits {
                *offset += start;
            }
            fits
        });
        let label = if source == "<loose>" {
            upper
        } else {
            format!("{source}/{upper}")
        };
        self.mounts.push(Mount {
            label,
            root,
            classic: mix.version() == MixVersion::Classic,
            index,
            group,
        });
        Ok(())
    }
}

fn read_external_map(path: &Path, cancelled: &dyn Fn() -> bool) -> io::Result<Vec<u8>> {
    let check_cancel = || {
        if cancelled() {
            Err(io::Error::other("Map reading cancelled"))
        } else {
            Ok(())
        }
    };
    check_cancel()?;
    let not_regular = || io::Error::new(io::ErrorKind::InvalidInput, "map must be a regular file");
    if !path.metadata()?.is_file() {
        return Err(not_regular());
    }

    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // A special file can replace the path after the metadata check.
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(not_regular());
    }
    if metadata.len() > MAX_MAP_SOURCE_BYTES {
        return Err(map_source_too_large());
    }
    read_map_chunks(file, MAX_MAP_SOURCE_BYTES, check_cancel)
}

fn map_source_too_large() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "map source exceeds 64 MiB")
}

fn read_map_chunks(
    reader: impl Read,
    limit: u64,
    check_cancel: impl Fn() -> io::Result<()>,
) -> io::Result<Vec<u8>> {
    const CHUNK_BYTES: u64 = 64 * 1024;
    let mut bytes = Vec::new();
    let mut input = reader.take(limit);
    while input.limit() > 0 {
        let read = input.by_ref().take(CHUNK_BYTES).read_to_end(&mut bytes)?;
        check_cancel()?;
        if (read as u64) < CHUNK_BYTES {
            break;
        }
    }
    if input.limit() == 0 {
        // Probe past the budget without extending the buffer if the file grew.
        match input.into_inner().read_exact(&mut [0]) {
            Ok(()) => return Err(map_source_too_large()),
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {}
            Err(error) => return Err(error),
        }
    }
    Ok(bytes)
}

fn map_nonempty_file(path: &Path) -> io::Result<Option<Mmap>> {
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // The directory entry can change after enumeration.
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    let file = match options.open(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        #[cfg(unix)]
        Err(error) if error.raw_os_error() == Some(libc::ELOOP) => return Ok(None),
        result => result?,
    };
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Ok(None);
    }
    // SAFETY: read-only map of asset data. Keep the files unmodified while
    // the AssetFs is alive.
    unsafe { Mmap::map(&file).map(Some) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_read_budget_checks_for_data_beyond_the_limit() {
        let source = b"fixture map";
        let limit = source.len() as u64;
        assert_eq!(
            read_map_chunks(&source[..], limit, || Ok(())).unwrap(),
            source
        );
        assert_eq!(
            read_map_chunks(&source[..], limit - 1, || Ok(()))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        let error = read_map_chunks(&source[..], limit, || {
            Err(io::Error::other("Map reading cancelled"))
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "Map reading cancelled");
        println!("The bounded reader accepts exact-length input, rejects one extra byte, and propagates cancellation.");
    }

    /// Build a classic MIX holding `files` (names hashed with the CRC scheme).
    pub(super) fn mix(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut entries: Vec<(u32, &[u8])> = files.iter().map(|(n, d)| (mix_id(n), *d)).collect();
        entries.sort_by_key(|e| e.0);
        let body_len: usize = entries.iter().map(|e| e.1.len()).sum();
        let mut out = Vec::new();
        out.extend((entries.len() as u16).to_le_bytes());
        out.extend((body_len as u32).to_le_bytes());
        let mut offset = 0u32;
        for (id, d) in &entries {
            out.extend(id.to_le_bytes());
            out.extend(offset.to_le_bytes());
            out.extend((d.len() as u32).to_le_bytes());
            offset += d.len() as u32;
        }
        for (_, d) in &entries {
            out.extend_from_slice(d);
        }
        out
    }

    fn install() -> Vec<(String, Vec<u8>)> {
        let cachemd = mix(&[("UNITTEM.PAL", b"cachemd palette")]);
        let tiles = mix(&[("CLEAR01.TEM", b"tile")]);
        vec![
            ("LANGMD.MIX".into(), mix(&[("A.TXT", b"from langmd")])),
            (
                "RA2MD.MIX".into(),
                mix(&[
                    ("A.TXT", b"from ra2md"),
                    ("B.TXT", b"from ra2md"),
                    ("CACHEMD.MIX", &cachemd),
                    ("ISOTEMMD.MIX", &tiles),
                ]),
            ),
            (
                "EXPANDMD01.MIX".into(),
                mix(&[("B.TXT", b"from expandmd01")]),
            ),
            (
                "EXPANDMD02.MIX".into(),
                mix(&[("B.TXT", b"from expandmd02")]),
            ),
            ("RULESMD.INI".into(), b"[General]".to_vec()),
        ]
    }

    #[test]
    fn engine_lookup_order() {
        let fs = AssetFs::from_files(install());
        let read = |n: &str| String::from_utf8(fs.read(n).unwrap().to_vec()).unwrap();
        assert_eq!(read("a.txt"), "from langmd", "LANGMD before RA2MD");
        assert_eq!(
            read("B.TXT"),
            "from expandmd02",
            "EXPANDMD99..00, higher first"
        );
        assert_eq!(
            read("UNITTEM.PAL"),
            "cachemd palette",
            "nested archive mounted"
        );
        assert_eq!(
            fs.locate("UNITTEM.PAL").unwrap().source,
            "RA2MD.MIX/CACHEMD.MIX"
        );
        assert_eq!(fs.locate("RULESMD.INI").unwrap().source, "<loose>");
        assert!(fs.read("MISSING.SHP").is_none());
    }

    #[test]
    fn large_mount_keeps_the_first_duplicate_and_indexes_all_other_files() {
        let names: Vec<_> = (0..4094).map(|i| format!("AUTHORED{i:04}.TXT")).collect();
        let mut files: Vec<(&str, &[u8])> = names
            .iter()
            .map(|name| (name.as_str(), b"first".as_slice()))
            .collect();
        files.push((&names[1024], b"second"));
        let archive = mix(&files);
        let fs = AssetFs::from_files(vec![("RA2MD.MIX".into(), archive)]);

        assert_eq!(fs.mounts[0].index.len(), names.len());
        for name in names {
            assert_eq!(fs.read(&name), Some(b"first".as_slice()), "{name}");
        }
        println!("Indexed 4,094 unique files and kept the first record for the duplicate ID.");
    }

    #[test]
    fn nested_mount_skips_out_of_body_records_and_keeps_archive_order() {
        let classic = mix(&[
            ("DUPLICATE.TXT", b"first"),
            ("DUPLICATE.TXT", b"second"),
            ("SIBLING.TXT", b"keep"),
        ]);
        let mut nested = 0x0001_0000u32.to_le_bytes().to_vec();
        nested.extend(classic);
        let body_size = u32::from_le_bytes(nested[6..10].try_into().unwrap());
        let first_duplicate = nested[10..46]
            .as_chunks::<12>()
            .0
            .iter()
            .position(|entry| entry[..4] == mix_id("DUPLICATE.TXT").to_le_bytes())
            .unwrap();
        let offset = 10 + first_duplicate * 12 + 4;
        nested[offset..offset + 4].copy_from_slice(&body_size.to_le_bytes());
        nested.extend([0; 20]);

        let fs = AssetFs::from_files(vec![
            ("RA2MD.MIX".into(), mix(&[("CACHEMD.MIX", &nested)])),
            ("LOCALMD.MIX".into(), mix(&[("DUPLICATE.TXT", b"fallback")])),
        ]);
        assert_eq!(fs.read("DUPLICATE.TXT"), Some(b"fallback".as_slice()));
        assert_eq!(fs.locate("DUPLICATE.TXT").unwrap().source, "LOCALMD.MIX");
        assert_eq!(fs.read("SIBLING.TXT"), Some(b"keep".as_slice()));
        assert_eq!(
            fs.locate("SIBLING.TXT").unwrap().source,
            "RA2MD.MIX/CACHEMD.MIX"
        );
        println!("Nested lookup kept its valid sibling and used the next archive for an invalid first duplicate.");
    }

    #[test]
    fn loose_only_lookup_never_searches_mounted_namespaces() {
        let mut files = install();
        let archived = AssetFs::from_files(install());
        assert!(archived.read("A.TXT").is_some());
        assert!(archived.read_loose("a.txt").is_none());
        assert!(archived.read_loose("B.TXT").is_none());
        assert!(archived.read_loose("UNITTEM.PAL").is_none());
        assert_eq!(archived.read_loose("rulesmd.ini"), Some(&b"[General]"[..]));
        files.push(("a.TxT".into(), b"override".to_vec()));
        let loose = AssetFs::from_files(files);
        assert_eq!(loose.read_loose("A.txt"), Some(&b"override"[..]));
        assert!(loose.read_loose("MISSING.SHP").is_none());
    }

    #[test]
    fn loose_files_win() {
        let mut files = install();
        files.push(("A.TXT".into(), b"loose".to_vec()));
        let fs = AssetFs::from_files(files);
        assert_eq!(fs.read("A.TXT"), Some(&b"loose"[..]));
    }

    #[test]
    fn theater_mounts_swap() {
        let mut fs = AssetFs::from_files(install());
        assert!(fs.read("CLEAR01.TEM").is_none());
        fs.set_theater(Theater::Temperate);
        assert_eq!(fs.read("CLEAR01.TEM"), Some(&b"tile"[..]));
        assert!(fs.read_base("CLEAR01.TEM").is_none());
        assert_eq!(fs.read_base("a.txt"), fs.read("A.TXT"));
        assert_eq!(fs.read_base("rulesmd.ini"), Some(&b"[General]"[..]));
        fs.set_theater(Theater::Snow);
        assert!(fs.read("CLEAR01.TEM").is_none());
        assert_eq!(Theater::from_map_name("newurban"), Some(Theater::NewUrban));
    }

    #[test]
    fn cancelled_theater_switch_restores_the_previous_cascade() {
        let mut fs = AssetFs::from_files(vec![
            ("RA2MD.MIX".into(), mix(&[("BASE.TXT", b"base")])),
            ("ISOTEMMD.MIX".into(), mix(&[("TILE.TXT", b"temperate")])),
            ("TEMPERAT.MIX".into(), mix(&[("ART.TXT", b"temperate")])),
            ("ISOSNOMD.MIX".into(), mix(&[("TILE.TXT", b"snow")])),
            ("SNOW.MIX".into(), mix(&[("ART.TXT", b"snow")])),
        ]);
        fs.set_theater(Theater::Temperate);
        let calls = std::cell::Cell::new(0);
        let error = fs
            .set_theater_with_cancel(Theater::Snow, &|| {
                calls.set(calls.get() + 1);
                calls.get() == 2
            })
            .unwrap_err();
        assert_eq!(error.to_string(), THEATER_MOUNT_CANCELLED);
        assert!(fs.theater() == Some(Theater::Temperate));
        assert_eq!(
            fs.mounts().collect::<Vec<_>>(),
            ["RA2MD.MIX", "ISOTEMMD.MIX", "TEMPERAT.MIX"]
        );
        assert_eq!(fs.read("BASE.TXT"), Some(b"base".as_slice()));
        assert_eq!(fs.read("TILE.TXT"), Some(b"temperate".as_slice()));
        assert_eq!(fs.read("ART.TXT"), Some(b"temperate".as_slice()));

        fs.set_theater_with_cancel(Theater::Snow, &|| false)
            .unwrap();
        assert!(fs.theater() == Some(Theater::Snow));
        assert_eq!(
            fs.mounts().collect::<Vec<_>>(),
            ["RA2MD.MIX", "ISOSNOMD.MIX", "SNOW.MIX"]
        );
        assert_eq!(fs.read("TILE.TXT"), Some(b"snow".as_slice()));
        assert_eq!(fs.read("ART.TXT"), Some(b"snow".as_slice()));
        println!(
            "A cancelled theater switch restored the old cascade and a retry selected the new one."
        );
    }
}

#[cfg(test)]
mod loose_open_tests;
