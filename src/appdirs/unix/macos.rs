//! User directories on macOS, which follow the XDG conventions like other Unix systems.

// std imports
use std::{env, path::PathBuf};

/// Returns the cache directory path.
///
/// # Returns
///
/// An `Option` containing the path to the cache directory, or `None` if it could not be determined.
pub(crate) fn cache_dir() -> Option<PathBuf> {
    env::var_os("XDG_CACHE_HOME")
        .and_then(dirs_sys::is_absolute_path)
        .or_else(|| dirs::home_dir().map(|h| h.join(".cache")))
}

/// Returns the configuration directory path.
///
/// # Returns
///
/// An `Option` containing the path to the configuration directory, or `None` if it could not be determined.
pub(crate) fn config_dir() -> Option<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .and_then(dirs_sys::is_absolute_path)
        .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
}
