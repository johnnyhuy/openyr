//! OpenYR application library: skirmish session setup shared by the
//! window binary and headless tests.

pub mod animation;
pub mod audio;
pub mod beams;
pub mod bombs;
pub mod cursor;
pub mod effects;
pub mod interaction;
pub mod limbo;
pub mod loading;
mod localization;
pub mod match_config;
pub mod menu;
pub mod mind;
pub mod radiation;
pub mod selection;
mod service;
pub mod session;
pub mod sidebar;
pub mod sinking;
pub mod snapshot;
pub mod trails;
pub mod visibility;

pub mod frontend;
pub mod movie;

#[cfg(test)]
pub(crate) fn retail_directory() -> std::path::PathBuf {
    if let Some(path) = std::env::var_os("OPENYR_GAMEDIR") {
        let path = std::path::PathBuf::from(path);
        assert!(
            path.is_dir(),
            "OPENYR_GAMEDIR is not a directory: {}",
            path.display()
        );
        path
    } else {
        std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default())
            .join("Games/RA2YR/prefix/drive_c/Westwood/RA2")
    }
}
