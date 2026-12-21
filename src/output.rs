//! Where the rendered image is written.

// std imports
use std::{
    fs::File,
    io::{self, Write},
    path::PathBuf,
};

/// Destination of the rendered image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// The standard output.
    Stdout,
    /// A file, created or truncated when it is opened.
    File(PathBuf),
}

impl Output {
    /// Opens the destination for writing.
    pub fn open(&self) -> io::Result<Box<dyn Write>> {
        Ok(match self {
            Self::Stdout => Box::new(io::stdout()),
            Self::File(path) => Box::new(File::create(path)?),
        })
    }
}

impl std::fmt::Display for Output {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stdout => f.write_str("stdout"),
            Self::File(path) => path.display().fmt(f),
        }
    }
}
