//! Disk access for saved matches.
use std::ffi::OsStr;
use std::fs::{File, Metadata, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
const TEMP_ATTEMPTS: usize = 32;

pub(super) enum Publish {
    Create,
    Replace,
}

pub(super) fn open(path: &Path) -> Result<File, String> {
    regular_len(path, std::fs::metadata(path))?;
    open_checked(path)
}

fn open_checked(path: &Path) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // A FIFO can replace the path after the metadata check.
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options
        .open(path)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    if regular_len(path, file.metadata())? > super::LIMIT as u64 {
        return Err(super::INVALID_SAVE.into());
    }
    Ok(file)
}

fn regular_len(path: &Path, metadata: std::io::Result<Metadata>) -> Result<u64, String> {
    let metadata = metadata.map_err(|e| format!("cannot inspect {}: {e}", path.display()))?;
    if metadata.is_file() {
        Ok(metadata.len())
    } else {
        Err(format!("Save must be a regular file: {}", path.display()))
    }
}

fn temporary(
    parent: &Path,
    destination: &OsStr,
    next: &AtomicU64,
) -> std::io::Result<(PathBuf, File)> {
    for _ in 0..TEMP_ATTEMPTS {
        let serial = next.fetch_add(1, Ordering::Relaxed);
        // Keep the sibling name short even when the destination reaches NAME_MAX.
        let path = parent.join(format!(
            ".openyr-save.{}.{serial}.pending",
            std::process::id()
        ));
        if path.file_name() == Some(destination) {
            continue;
        }
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "no unused temporary save file after 32 attempts",
    ))
}

pub(super) fn write(path: &Path, bytes: &[u8], publish: Publish) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let name = path.file_name().ok_or("save path has no filename")?;
    let (temp, mut file) = temporary(parent, name, &NEXT_TEMP)
        .map_err(|e| format!("cannot create temporary save in {}: {e}", parent.display()))?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        match publish {
            Publish::Create => {
                std::fs::hard_link(&temp, path)?;
                let _ = std::fs::remove_file(&temp);
                Ok(())
            }
            Publish::Replace => std::fs::rename(&temp, path),
        }
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(temp);
        if matches!(publish, Publish::Create) && e.kind() == std::io::ErrorKind::AlreadyExists {
            return Err(format!(
                "The name \"{}\" is already in use. Choose another name or try again.",
                name.to_string_lossy()
            ));
        }
        return Err(format!("cannot save {}: {e}", path.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
