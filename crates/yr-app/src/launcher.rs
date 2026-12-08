//! Finder launch defaults and remembered retail-data location.

use std::path::{Path, PathBuf};

pub const DEFAULT_MAP: &str = "EB1.MMX";
pub const USAGE: &str = "openyr [<gamedir> [<map> [scale]]] [--free-for-all] [--load <file>] [--save <file>] [--ticks <end-tick>] [--frames <dir> <tick>...] [--passive]";

#[cfg(target_os = "macos")]
const CHOOSE_INSTALL: &str = r#"try
    return POSIX path of (choose folder with prompt "Choose your Red Alert 2: Yuri's Revenge folder for OpenYR. It must contain ra2.mix and ra2md.mix.")
on error number -128
    return ""
end try"#;

#[cfg(target_os = "macos")]
const SHOW_ERROR: &str = "on run argv\ndisplay alert \"OpenYR could not start\" message (item 1 of argv) as critical\nend run";

fn preferences(home: &Path) -> PathBuf {
    home.join("Library/Application Support/OpenYR/game-directory.json")
}

fn remembered(home: &Path) -> Option<PathBuf> {
    let bytes = crate::preferences_storage::read(&preferences(home)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn discover(home: Option<&Path>, override_path: Option<&Path>) -> Result<Option<PathBuf>, String> {
    if let Some(path) = override_path {
        validate_install(path).map_err(|e| format!("OPENYR_GAMEDIR {}: {e}", path.display()))?;
        return Ok(Some(path.to_path_buf()));
    }
    Ok(home.and_then(|home| {
        remembered(home)
            .filter(|p| p.is_absolute() && validate_install(p).is_ok())
            .or_else(|| {
                let path = home.join("Games/RA2YR/prefix/drive_c/Westwood/RA2");
                validate_install(&path).is_ok().then_some(path)
            })
    }))
}

fn remember(home: &Path, path: &Path) -> Result<(), String> {
    let file = preferences(home);
    let bytes = serde_json::to_vec(path).map_err(|e| e.to_string())?;
    crate::preferences_storage::write(&file, &bytes)
        .map_err(|e| format!("cannot remember game directory: {e}"))
}

#[cfg(target_os = "macos")]
fn choose_install() -> Result<Option<PathBuf>, String> {
    // Paths are returned as data, never interpolated into a script or shell.
    let output = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", CHOOSE_INSTALL])
        .output()
        .map_err(|e| format!("cannot open game folder chooser: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "cannot open game folder chooser: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let path = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
    let path = path.strip_suffix('\n').unwrap_or(&path);
    Ok((!path.is_empty()).then(|| PathBuf::from(path)))
}

#[cfg(not(target_os = "macos"))]
fn choose_install() -> Result<Option<PathBuf>, String> {
    Err("game data not found; supply a game directory or set OPENYR_GAMEDIR".into())
}

pub fn choose_and_remember_install() -> Result<Option<String>, String> {
    let Some(path) = choose_install()? else {
        return Ok(None);
    };
    accept_install(
        &path,
        std::env::var_os("HOME").map(PathBuf::from).as_deref(),
    )
    .map(Some)
}

fn validate_install(path: &Path) -> Result<String, String> {
    let fs = yr_assets::AssetFs::open(path).map_err(|e| e.to_string())?;
    for name in ["ra2.mix", "ra2md.mix"] {
        let bytes = fs
            .read_loose(name)
            .ok_or_else(|| format!("The selected folder needs a nonempty regular {name}"))?;
        let archive = yr_formats::MixArchive::parse(bytes).map_err(|e| format!("{name}: {e}"))?;
        if archive.entries().is_empty() {
            return Err(format!("{name} is empty"));
        }
    }
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| "Game directory path must be UTF-8".into())
}

fn accept_install(path: &Path, home: Option<&Path>) -> Result<String, String> {
    let text = validate_install(path)?;
    if let Some(home) = home {
        remember(home, path)?;
    }
    Ok(text)
}

fn default_directory(interactive: bool) -> Result<Option<String>, String> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let override_path = std::env::var_os("OPENYR_GAMEDIR").map(PathBuf::from);
    let path = match discover(home.as_deref(), override_path.as_deref())? {
        Some(path) => path,
        None if interactive => {
            let Some(path) = choose_install()? else {
                return Ok(None);
            };
            validate_install(&path)?;
            if let Some(home) = home {
                if let Err(e) = remember(&home, &path) {
                    eprintln!("OpenYR: {e}");
                }
            }
            path
        }
        None => {
            return Err("game data not found; supply a game directory or set OPENYR_GAMEDIR".into())
        }
    };
    path.into_os_string()
        .into_string()
        .map(Some)
        .map_err(|_| "game directory path must be UTF-8".into())
}

/// Explicit directories bypass discovery. Flags alone use defaults without
/// opening a chooser, so headless jobs never wait for desktop input.
pub fn arguments(args: &[String]) -> Result<Option<Vec<String>>, String> {
    complete_arguments(args, || default_directory(args.is_empty()))
}

fn complete_arguments(
    args: &[String],
    default_directory: impl FnOnce() -> Result<Option<String>, String>,
) -> Result<Option<Vec<String>>, String> {
    let mut out = args.to_vec();
    if out.first().is_none_or(|s| s.starts_with('-')) {
        let Some(dir) = default_directory()? else {
            return Ok(None);
        };
        out.insert(0, dir);
    }
    if out.get(1).is_none_or(|s| s.starts_with('-')) {
        out.insert(1, DEFAULT_MAP.to_owned());
    }
    Ok(Some(out))
}

pub fn show_error(message: &str) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", SHOW_ERROR, "--", message])
        .status();
    #[cfg(not(target_os = "macos"))]
    let _ = message;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "openyr-launcher-storage-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(preferences(&root).parent().unwrap()).unwrap();
            Self(root)
        }
        fn legacy_temporary(&self) -> PathBuf {
            preferences(&self.0).with_extension(format!("{}.tmp", std::process::id()))
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn remembered_directory_preserves_occupied_temporary_file() {
        let scratch = Scratch::new();
        let temporary = scratch.legacy_temporary();
        std::fs::write(&temporary, b"unrelated bytes").unwrap();
        let game = scratch.0.join("game with spaces");
        remember(&scratch.0, &game).unwrap();
        assert_eq!(std::fs::read(&temporary).unwrap(), b"unrelated bytes");
        assert_eq!(remembered(&scratch.0), Some(game));
        println!(
            "Remembered game folder round-trips while the occupied temporary file stays intact."
        );
    }

    #[test]
    #[cfg(unix)]
    fn remembered_directory_preserves_temporary_symlink_target() {
        let scratch = Scratch::new();
        let unrelated = scratch.0.join("unrelated");
        std::fs::write(&unrelated, b"protected target bytes").unwrap();
        let temporary = scratch.legacy_temporary();
        std::os::unix::fs::symlink(&unrelated, &temporary).unwrap();
        let game = scratch.0.join("custom game");
        remember(&scratch.0, &game).unwrap();
        assert_eq!(
            std::fs::read(&unrelated).unwrap(),
            b"protected target bytes"
        );
        assert!(std::fs::symlink_metadata(temporary)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(remembered(&scratch.0), Some(game));
        println!("Remembered game folder preserves the occupied symlink and its target bytes.");
    }

    #[test]
    fn remembered_directory_cleans_failed_publication_before_retry() {
        let scratch = Scratch::new();
        let destination = preferences(&scratch.0);
        std::fs::create_dir(&destination).unwrap();
        std::fs::write(destination.join("keep"), b"protected destination").unwrap();
        let before = std::fs::read_dir(destination.parent().unwrap())
            .unwrap()
            .count();
        let game = scratch.0.join("custom game");
        assert!(remember(&scratch.0, &game)
            .unwrap_err()
            .contains("cannot remember game directory"));
        assert_eq!(
            std::fs::read(destination.join("keep")).unwrap(),
            b"protected destination"
        );
        assert_eq!(
            std::fs::read_dir(destination.parent().unwrap())
                .unwrap()
                .count(),
            before
        );
        std::fs::remove_dir_all(&destination).unwrap();
        remember(&scratch.0, &game).unwrap();
        assert_eq!(remembered(&scratch.0), Some(game));
        println!("Failed publication preserves the destination, removes its owned scratch file and permits retry.");
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn native_dialog_scripts_compile_without_opening_ui() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let path = std::env::temp_dir().join(format!("openyr-dialog-{}.scpt", std::process::id()));
        for script in [CHOOSE_INSTALL, SHOW_ERROR] {
            let mut child = Command::new("/usr/bin/osacompile")
                .arg("-o")
                .arg(&path)
                .arg("-")
                .stdin(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(script.as_bytes())
                .unwrap();
            let output = child.wait_with_output().unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            std::fs::remove_file(&path).unwrap();
        }
    }

    fn fixture_install(path: &Path) {
        std::fs::create_dir_all(path).unwrap();
        let mut bytes = Vec::new();
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(4u32.to_le_bytes());
        bytes.extend(yr_formats::mix_id("DUMMY").to_le_bytes());
        bytes.extend(0u32.to_le_bytes());
        bytes.extend(4u32.to_le_bytes());
        bytes.extend(b"DATA");
        for name in ["RA2.MIX", "ra2md.mix"] {
            std::fs::write(path.join(name), &bytes).unwrap();
        }
    }

    #[test]
    fn selected_install_rejects_ambiguous_files_before_remembering() {
        for names in [
            ["RULESMD.INI", "rulesmd.ini"],
            ["rulesmd.ini", "RULESMD.INI"],
        ] {
            let scratch = Scratch::new();
            let previous = scratch.0.join("previous");
            fixture_install(&previous);
            accept_install(&previous, Some(&scratch.0)).unwrap();
            let selected = scratch.0.join("selected");
            fixture_install(&selected);
            std::fs::write(selected.join(names[0]), b"first rules").unwrap();
            std::fs::write(selected.join(names[1]), b"second rules").unwrap();
            // A case-insensitive volume cannot represent this collision.
            if std::fs::read(selected.join(names[0])).unwrap() == b"second rules" {
                continue;
            }
            let before = std::fs::read(preferences(&scratch.0)).unwrap();
            assert!(accept_install(&selected, Some(&scratch.0)).is_err());
            assert_eq!(std::fs::read(preferences(&scratch.0)).unwrap(), before);
            assert_eq!(remembered(&scratch.0), Some(previous));
            assert_eq!(
                std::fs::read(selected.join(names[0])).unwrap(),
                b"first rules"
            );
            assert_eq!(
                std::fs::read(selected.join(names[1])).unwrap(),
                b"second rules"
            );
        }
        println!("Both ambiguous loose-file creation orders reject before changing the remembered folder or source bytes.");
    }

    #[test]
    #[cfg(unix)]
    fn selected_install_rejects_symlink_archives_before_remembering() {
        let scratch = Scratch::new();
        let previous = scratch.0.join("previous");
        fixture_install(&previous);
        accept_install(&previous, Some(&scratch.0)).unwrap();
        let selected = scratch.0.join("selected");
        fixture_install(&selected);
        let archive = selected.join("ra2md.mix");
        std::fs::remove_file(&archive).unwrap();
        std::os::unix::fs::symlink(previous.join("ra2md.mix"), &archive).unwrap();
        let before = std::fs::read(preferences(&scratch.0)).unwrap();
        assert!(accept_install(&selected, Some(&scratch.0)).is_err());
        assert_eq!(std::fs::read(preferences(&scratch.0)).unwrap(), before);
        assert_eq!(remembered(&scratch.0), Some(previous));
        assert!(std::fs::symlink_metadata(archive)
            .unwrap()
            .file_type()
            .is_symlink());
        println!("A required archive ignored by the actual VFS rejects without replacing the remembered folder or symlink.");
    }

    #[test]
    fn selected_install_retains_previous_folder_on_invalid_archives_then_recovers() {
        let scratch = Scratch::new();
        let previous = scratch.0.join("previous");
        fixture_install(&previous);
        accept_install(&previous, Some(&scratch.0)).unwrap();
        let before = std::fs::read(preferences(&scratch.0)).unwrap();
        let selected = scratch.0.join("selected");
        fixture_install(&selected);
        for bytes in [&b""[..], &b"invalid MIX"[..], &[0u8; 6][..], &[0u8; 10][..]] {
            std::fs::write(selected.join("ra2md.mix"), bytes).unwrap();
            assert!(accept_install(&selected, Some(&scratch.0)).is_err());
            assert_eq!(std::fs::read(preferences(&scratch.0)).unwrap(), before);
        }
        fixture_install(&selected);
        assert_eq!(
            accept_install(&selected, Some(&scratch.0)).unwrap(),
            selected.to_str().unwrap()
        );
        assert_eq!(remembered(&scratch.0), Some(selected));
        println!("Empty, malformed, truncated and entryless required archives preserve the previous folder; valid mixed-case archives recover.");
    }

    #[test]
    fn selected_install_is_validated_before_remembering() {
        let root =
            std::env::temp_dir().join(format!("openyr-folder-selection-{}", std::process::id()));
        let game = root.join("game");
        let home = root.join("home");
        std::fs::create_dir_all(&game).unwrap();
        for name in ["RA2.MIX", "ra2md.mix"] {
            std::fs::write(game.join(name), []).unwrap();
        }
        assert!(accept_install(&game, Some(&home)).is_err());
        assert!(remembered(&home).is_none());
        let mut bytes = Vec::new();
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(4u32.to_le_bytes());
        bytes.extend(yr_formats::mix_id("DUMMY").to_le_bytes());
        bytes.extend(0u32.to_le_bytes());
        bytes.extend(4u32.to_le_bytes());
        bytes.extend(b"DATA");
        for name in ["RA2.MIX", "ra2md.mix"] {
            std::fs::write(game.join(name), &bytes).unwrap();
        }
        assert_eq!(
            accept_install(&game, Some(&home)).unwrap(),
            game.to_str().unwrap()
        );
        assert_eq!(remembered(&home), Some(game));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn arguments_preserve_explicit_paths_and_headless_options() {
        let args = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        let defaults = || Ok(Some("/retail path".to_owned()));
        assert_eq!(
            complete_arguments(&[], defaults).unwrap().unwrap(),
            ["/retail path", "EB1.MMX"]
        );
        assert_eq!(
            complete_arguments(&args("--frames proof 300 --passive"), defaults)
                .unwrap()
                .unwrap(),
            [
                "/retail path",
                "EB1.MMX",
                "--frames",
                "proof",
                "300",
                "--passive"
            ]
        );
        for input in [
            "/explicit",
            "/explicit --ticks 300",
            "/explicit MYMAP.MMX 2 --ticks 300",
        ] {
            let result = complete_arguments(&args(input), || {
                panic!("explicit directory must bypass discovery")
            })
            .unwrap()
            .unwrap();
            assert_eq!(result[0], "/explicit");
            assert_eq!(
                result[1],
                if input.contains("MYMAP") {
                    "MYMAP.MMX"
                } else {
                    DEFAULT_MAP
                }
            );
        }
        assert!(complete_arguments(&[], || Ok(None)).unwrap().is_none());
    }

    #[test]
    fn discovery_checks_overrides_remembers_paths_and_recovers_from_stale_preferences() {
        let scratch = Scratch::new();
        let root = &scratch.0;
        let home = root.join("home");
        let standard = home.join("Games/RA2YR/prefix/drive_c/Westwood/RA2");
        let custom = root.join("custom \"game\" with spaces");
        fixture_install(&standard);
        fixture_install(&custom);
        assert_eq!(discover(Some(&home), None).unwrap(), Some(standard.clone()));
        remember(&home, &custom).unwrap();
        assert_eq!(discover(Some(&home), None).unwrap(), Some(custom.clone()));
        assert_eq!(
            discover(Some(&home), Some(&standard)).unwrap(),
            Some(standard.clone())
        );
        assert!(discover(Some(&home), Some(root)).is_err());
        let preference = std::fs::read(preferences(&home)).unwrap();
        let archive = custom.join("ra2md.mix");
        for invalid in [b"".as_slice(), b"invalid MIX"] {
            std::fs::write(&archive, invalid).unwrap();
            let discovered = discover(Some(&home), None).unwrap();
            println!(
                "Remembered archive with {} bytes selected {discovered:?}",
                invalid.len()
            );
            assert_eq!(discovered, Some(standard.clone()));
            let error = discover(Some(&home), Some(&custom)).unwrap_err();
            println!("Explicit override reports {error}");
            assert!(
                error.contains("OPENYR_GAMEDIR") && error.contains("ra2md.mix"),
                "{error}"
            );
            assert_eq!(std::fs::read(preferences(&home)).unwrap(), preference);
        }
        std::fs::remove_file(&archive).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(standard.join("ra2md.mix"), &archive).unwrap();
            assert_eq!(discover(Some(&home), None).unwrap(), Some(standard.clone()));
            assert!(discover(Some(&home), Some(&custom)).is_err());
            std::fs::remove_file(&archive).unwrap();
        }
        assert_eq!(discover(Some(&home), None).unwrap(), Some(standard.clone()));
        fixture_install(&custom);
        assert_eq!(discover(Some(&home), None).unwrap(), Some(custom.clone()));
        assert_eq!(std::fs::read(preferences(&home)).unwrap(), preference);
        println!("Repaired remembered install takes precedence again.");
        std::fs::remove_file(&archive).unwrap();
        assert_eq!(discover(Some(&home), None).unwrap(), Some(standard.clone()));
        for bytes in [b"bad json".to_vec(), vec![b' '; 16 * 1024 + 1]] {
            std::fs::write(preferences(&home), bytes).unwrap();
            assert_eq!(discover(Some(&home), None).unwrap(), Some(standard.clone()));
        }
        let preference_path = preferences(&home);
        std::fs::remove_file(&preference_path).unwrap();
        std::fs::create_dir(&preference_path).unwrap();
        assert_eq!(discover(Some(&home), None).unwrap(), Some(standard.clone()));
        assert!(preference_path.is_dir());
        println!("A directory at the remembered preference path also falls through.");
        std::fs::remove_file(standard.join("ra2md.mix")).unwrap();
        assert_eq!(discover(Some(&home), None).unwrap(), None);
        assert_eq!(discover(None, None).unwrap(), None);
    }
}
