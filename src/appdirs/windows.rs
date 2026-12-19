//! Directories on Windows.

// std imports
use std::path::PathBuf;

// third-party imports
use known_folders::{KnownFolder, get_known_folder_path};

pub(crate) use dirs::{cache_dir, config_dir};

/// Returns the system-wide configuration directories.
///
/// # Returns
///
/// A vector containing the paths to the system-wide configuration directories.
pub(crate) fn system_config_dirs() -> Vec<PathBuf> {
    get_known_folder_path(KnownFolder::ProgramData)
        .into_iter()
        .collect()
}
