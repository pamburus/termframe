//! Records a live terminal session as an asciicast.

// third-party imports
use anyhow::Result;

// local imports
use super::Recording;

/// A recorded session, with the cast as it was written.
pub struct Recorded {
    /// The parsed recording, or why the session did not produce one.
    pub recording: Result<Recording>,
    /// The asciicast text, kept so that the session is not lost if it cannot be used.
    pub cast: Vec<u8>,
}

/// Records an interactive terminal session running `command`, or the user's shell.
///
/// `started` is called, on a thread of its own, once the session has started.
pub fn record(command: Option<&str>, started: impl FnOnce() + Send + 'static) -> Result<Recorded> {
    imp::record(command, started)
}

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as imp;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as imp;
