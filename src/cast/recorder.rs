//! Records a live terminal session as an asciicast.

// std imports
use std::sync::atomic::AtomicBool;

// third-party imports
use anyhow::Result;
use itertools::Itertools;
use shell_escape::escape;

// local imports
use super::Recording;

/// Encodes argv for asciinema's shell command interface.
pub(crate) fn encode_command(program: &str, args: &[String]) -> String {
    // Quote even shell-safe program names so reserved words stay executable names.
    let program = match escape(program.into()) {
        std::borrow::Cow::Borrowed(program) => format!("'{program}'"),
        std::borrow::Cow::Owned(program) => program,
    };
    std::iter::once(program.into())
        .chain(args.iter().map(|arg| escape(arg.as_str().into())))
        .join(" ")
}

/// A recorded session, with the cast as it was written.
pub struct Recorded {
    /// The parsed recording, or why the session did not produce one.
    pub recording: Result<Recording>,
    /// The asciicast text, kept so that the session is not lost if it cannot be used.
    pub cast: Vec<u8>,
}

/// Records an interactive terminal session running `command`, or the user's shell.
///
/// Supply an already encoded shell command line when passing `Some`.
/// `started` is called, on a thread of its own, once the session has started.
/// The caller must give the recording exclusive use of its terminal until it returns.
/// On Unix, keep the host process group in the foreground when using a controlling terminal.
pub fn record(command: Option<&str>, started: impl FnOnce() + Send + 'static) -> Result<Recorded> {
    record_with_cancellation(command, started, &AtomicBool::new(false))
}

/// Records a session with caller-controlled cancellation.
///
/// Supply an already encoded shell command line when passing `Some`.
/// On Unix, a flag already set at entry prevents startup and returns an interrupted
/// error. Cancellation while waiting for the child or draining its output returns
/// the bytes read so far with an interrupted recording result. Once the child and
/// output are complete, cancellation can shorten the wait for the start callback
/// without changing the result. Windows always reports that recording is unsupported.
/// The caller owns signal handlers and process exit policy and must give the
/// recording exclusive use of its terminal until it returns. When using a controlling
/// terminal on Unix, keep the host process group in the foreground until then.
pub fn record_with_cancellation(
    command: Option<&str>,
    started: impl FnOnce() + Send + 'static,
    cancelled: &AtomicBool,
) -> Result<Recorded> {
    imp::record(command, started, cancelled)
}

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as imp;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as imp;
