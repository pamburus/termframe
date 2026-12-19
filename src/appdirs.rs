// std imports
use std::path::PathBuf;

/// A structure to hold application directories.
#[allow(dead_code)]
pub struct AppDirs {
    /// Directory for cache files.
    pub cache_dir: PathBuf,
    /// Directory for configuration files.
    pub config_dir: PathBuf,
    /// Directories for system-wide configuration files.
    pub system_config_dirs: Vec<PathBuf>,
}

impl AppDirs {
    /// Creates a new `AppDirs` instance with the given application name.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the application.
    ///
    /// # Returns
    ///
    /// An `Option` containing the `AppDirs` instance if successful, or `None` if any directory could not be determined.
    pub fn new(name: &str) -> Option<Self> {
        let cache_dir = imp::cache_dir()?.join(name);
        let config_dir = imp::config_dir()?.join(name);
        let system_config_dirs = imp::system_config_dirs()
            .into_iter()
            .map(|d| d.join(name))
            .collect();
        Some(Self {
            cache_dir,
            config_dir,
            system_config_dirs,
        })
    }
}

// Each platform has its own conventions for these directories.
#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as imp;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as imp;
