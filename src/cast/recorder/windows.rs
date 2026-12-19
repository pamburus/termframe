//! Recording is not available on Windows.

// third-party imports
use anyhow::{Result, bail};

// local imports
use super::Recorded;

/// Reports that recording is not supported.
pub fn record(
    _command: Option<&str>,
    _started: impl FnOnce() + Send + 'static,
    _: &std::sync::atomic::AtomicBool,
) -> Result<Recorded> {
    bail!("recording a terminal session is not supported on this platform")
}
