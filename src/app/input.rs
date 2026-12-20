//! Source identity, preflight and buffered input acquisition.

use std::{
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
};

use anyhow::{Context, anyhow};
use same_file::Handle;

use crate::{error::Result, output::Output};

/// Where buffered application input is read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// The standard input.
    Stdin,
    /// A file.
    File(PathBuf),
}

pub(super) fn with_file<T>(
    path: &Path,
    read: impl FnOnce(BufReader<File>) -> anyhow::Result<T>,
) -> Result<T> {
    let file = File::open(path).with_context(|| format!("error opening {}", path.display()))?;
    Ok(read(BufReader::new(file)).with_context(|| format!("error reading {}", path.display()))?)
}

pub(super) fn regular_file_handle(path: &Path) -> Option<Handle> {
    std::fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file())
        .then(|| Handle::from_path(path).ok())
        .flatten()
}

/// Refuses an output that is the asciicast being read.
///
/// Writing the SVG truncates the output first, so it must not be the recording being read,
/// whether that is named by its path or given on stdin.
/// Only regular files are opened for the comparison: opening a named pipe blocks.
pub(super) fn ensure_distinct(
    output: &Output,
    input: impl FnOnce() -> Option<Handle>,
) -> Result<()> {
    let Output::File(output) = output else {
        return Ok(());
    };
    if let Some(output_handle) = regular_file_handle(output)
        && input().is_some_and(|input| output_handle == input)
    {
        return Err(anyhow!(
            "the output {} is the cast being rendered; choose another output file",
            output.display()
        )
        .into());
    }
    Ok(())
}
