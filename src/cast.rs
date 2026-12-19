//! Asciicast recordings: reading them, recording live sessions, and saving them.

// std imports
use std::path::{Path, PathBuf};

// third-party imports
use anyhow::{Context, Result, bail};

// sub-modules
mod format;
mod recorder;

// re-exports
pub use format::parse;
pub(crate) use recorder::encode_command;
pub use recorder::{Recorded, record, record_with_cancellation};

/// Maximum supported terminal grid size, in cells.
///
/// The pinned termwiz surface eagerly allocates the whole grid. This budget
/// supports a 2000x1000 or 1000x2000 terminal (about eight times the largest
/// default auto-size of 240x1024) while rejecting headers that would allocate
/// hundreds of megabytes for a recording that may be empty.
pub const MAX_TERMINAL_CELLS: usize = 2_000_000;

/// One output event from an asciicast recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// Time since the start of the recording, in seconds.
    pub time: f64,
    /// Text written to the terminal, including escape sequences.
    pub data: String,
}

/// A parsed asciicast recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    /// Terminal width in columns from the recording header.
    pub width: u16,
    /// Terminal height in rows from the recording header.
    pub height: u16,
    /// Output events in recording order.
    pub events: Vec<Event>,
}

/// Parses an asciicast recording from a file.
pub fn parse_file(path: &Path) -> Result<Recording> {
    let file =
        std::fs::File::open(path).with_context(|| format!("error opening {}", path.display()))?;
    parse(std::io::BufReader::new(file))
        .with_context(|| format!("error reading {}", path.display()))
}

/// Saves an asciicast to a new file, readable only by the user, in the temporary directory.
pub fn save(cast: &[u8]) -> Result<PathBuf> {
    use std::io::Write;

    let mut file = tempfile::Builder::new()
        .prefix("termframe-recording-")
        .suffix(".cast")
        .tempfile()?;
    file.write_all(cast)?;
    Ok(file.keep()?.1)
}

/// Checks that a terminal grid has a supported size.
pub fn validate_grid(width: u16, height: u16) -> Result<()> {
    anyhow::ensure!(
        width > 0 && height > 0,
        "cast terminal dimensions must be positive"
    );
    let cells = usize::from(width)
        .checked_mul(usize::from(height))
        .context("cast header dimensions overflow")?;
    if cells > MAX_TERMINAL_CELLS {
        bail!("cast header requests {cells} cells; the maximum supported is {MAX_TERMINAL_CELLS}");
    }
    Ok(())
}

#[cfg(test)]
mod tests;
