use std::path::PathBuf;

pub(crate) fn install_dir() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENYR_GAMEDIR") {
        let dir = PathBuf::from(path);
        assert!(
            dir.is_dir(),
            "OPENYR_GAMEDIR is not a directory: {}",
            dir.display()
        );
        return Some(dir);
    }

    let dir =
        PathBuf::from(std::env::var_os("HOME")?).join("Games/RA2YR/prefix/drive_c/Westwood/RA2");
    dir.is_dir().then_some(dir)
}
