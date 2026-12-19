//! Directories on Unix systems.

// std imports
use std::path::PathBuf;

/// Returns the system-wide configuration directories.
///
/// # Returns
///
/// A vector containing the paths to the system-wide configuration directories.
pub(crate) fn system_config_dirs() -> Vec<PathBuf> {
    vec![PathBuf::from("/etc")]
}

// macOS keeps user configuration in the XDG locations, like other Unix systems,
// and not where the platform convention would put it.
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::{cache_dir, config_dir};

#[cfg(not(target_os = "macos"))]
pub(crate) use dirs::{cache_dir, config_dir};
