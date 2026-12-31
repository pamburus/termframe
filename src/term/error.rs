use std::{io, time::Duration};

/// Result of a terminal operation.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Errors from command execution and terminal I/O.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The command reached its deadline. Captured output remains available.
    #[error("command timed out after {limit:?}")]
    Timeout { limit: Duration },

    /// Reading, writing or waiting for the child failed.
    #[error(transparent)]
    Io(#[from] io::Error),

    /// A terminal operation failed with additional context.
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}
