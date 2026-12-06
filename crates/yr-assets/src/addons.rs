use super::{map_nonempty_file, AssetFs, Backing};
use std::collections::HashSet;
use std::fs::{self, ReadDir};
use std::io;
use std::path::Path;
use yr_formats::IniFile;

pub(super) struct AddonAsset {
    pub(super) root: usize,
    pub(super) source: String,
}

impl AssetFs {
    pub(super) fn load_addons(&mut self, dir: &Path) -> io::Result<()> {
        let Some(packs) = optional_directory(&dir.join("addons"))? else {
            return Ok(());
        };
        let mut packs = packs.collect::<io::Result<Vec<_>>>()?;
        packs.sort_by_key(fs::DirEntry::file_name);

        for pack in packs {
            if !pack.file_type()?.is_dir() {
                continue;
            }
            let pack_path = pack.path();
            self.load_addon_ini(&pack_path)?;
            let Some(assets) = optional_directory(&pack_path.join("assets"))? else {
                continue;
            };
            let source = format!("addons/{}/assets", pack.file_name().to_string_lossy());
            let mut names = HashSet::new();
            for entry in assets {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().to_ascii_uppercase();
                if !matches!(
                    name.rsplit_once('.'),
                    Some((_, "SHP" | "VXL" | "HVA" | "PAL"))
                ) || !entry.file_type()?.is_file()
                {
                    continue;
                }
                let Some(map) = map_nonempty_file(&entry.path())? else {
                    continue;
                };
                if !names.insert(name.clone()) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("ambiguous add-on asset {name:?} in {source}"),
                    ));
                }
                let root = self.roots.len();
                self.roots.push(Backing::Mapped(map));
                self.addon_assets.insert(
                    name,
                    AddonAsset {
                        root,
                        source: source.clone(),
                    },
                );
            }
        }
        Ok(())
    }

    fn load_addon_ini(&mut self, pack: &Path) -> io::Result<()> {
        let mut names = HashSet::new();
        for entry in fs::read_dir(pack)? {
            let entry = entry?;
            let name = entry.file_name().to_ascii_uppercase();
            let Some(name @ ("RULESMD.INI" | "ARTMD.INI")) = name.to_str() else {
                continue;
            };
            if !entry.file_type()?.is_file() {
                continue;
            }
            let Some(bytes) = map_nonempty_file(&entry.path())? else {
                continue;
            };
            if !names.insert(name.to_owned()) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("ambiguous add-on INI {name:?} in {}", pack.display()),
                ));
            }
            let patch = IniFile::parse(&String::from_utf8_lossy(&bytes));
            self.addon_ini
                .entry(name.to_owned())
                .or_default()
                .merge_from(&patch);
        }
        Ok(())
    }
}

fn optional_directory(path: &Path) -> io::Result<Option<ReadDir>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::read_dir(path).map(Some),
        Ok(_) => Ok(None),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
