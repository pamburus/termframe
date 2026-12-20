//! Turns an asciicast or a live terminal session into an animated SVG.

// std imports
use std::{
    collections::HashMap,
    io::{self, BufRead},
};

use anyhow::Context;
use same_file::Handle;

// local imports
use crate::Convert;
use crate::{
    animation::{self, CaptureOptions},
    cast::{self, Recording},
    config::animation::Animation,
    error::Result,
    output::Output,
    render::{FontOptions, svg},
};

pub use super::input::Input;
use super::input::{ensure_distinct, regular_file_handle, with_file};

mod live;
pub use live::{LiveRecorder, Notices};

/// Resolved appearance for animation.
pub use crate::appearance::Appearance;

/// The recording to animate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// An asciicast read from the input.
    Cast(Input),
    /// A live session of `command`, or of the user's shell, recorded until it ends.
    Record {
        /// An already encoded recorder command line, or `None` for the default shell.
        command: Option<String>,
    },
}

/// What to animate and how.
pub struct Request {
    /// The recording to animate.
    pub source: Source,
    /// Where the SVG is written.
    pub output: Output,
    /// Window title, instead of the one the source suggests.
    pub title: Option<String>,
    /// Recording timestamp where playback starts, in seconds.
    pub start_at: f64,
}

/// Appearance and playback policy for an animated SVG.
pub struct Options<'a> {
    pub appearance: Appearance,
    pub env: &'a HashMap<String, String>,
    pub timing: Animation,
}

/// Animates the requested recording and writes the SVG to the output.
///
/// The fonts are prepared by `fonts` from the characters that the animation shows.
/// A live session cannot be repeated, so one that cannot be rendered is saved as an asciicast.
/// The built-in live recorder requires exclusive use of the terminal. On Unix, the
/// host process group must stay in the foreground when using a controlling terminal.
pub fn run<'a, F>(request: Request, options: Options<'a>, fonts: F, notices: Notices) -> Result<()>
where
    F: FnOnce(&str) -> Result<FontOptions>,
{
    run_with_recorder(
        request,
        options,
        fonts,
        LiveRecorder::new(cast::record, notices).with_backend("asciinema"),
    )
}

/// Animates a recording using a caller-provided live recorder.
///
/// The recorder callback receives the supplied command line unchanged.
pub fn run_with_recorder<'a, F, R>(
    request: Request,
    options: Options<'a>,
    fonts: F,
    recorder: LiveRecorder<R>,
) -> Result<()>
where
    F: FnOnce(&str) -> Result<FontOptions>,
    R: FnOnce(Option<&str>, Box<dyn FnOnce() + Send>) -> anyhow::Result<cast::Recorded>,
{
    match &request.source {
        Source::Cast(Input::Stdin) => run_redirected_cast(
            request,
            options,
            fonts,
            || io::stdin().lock(),
            Handle::stdin().ok(),
        ),
        Source::Cast(input @ Input::File(path)) => {
            ensure_distinct(&request.output, || regular_file_handle(path))?;
            let recording = with_file(path, cast::parse)?;
            let title = request.title.clone().or_else(|| default_title(input));
            render(&recording, &request, options, title, fonts)
        }
        Source::Record { command } => {
            let title = request.title.clone().or_else(|| command.clone());
            recorder.run(command.as_deref(), &request.output, |recording| {
                render(recording, &request, options, title, fonts)
            })
        }
    }
}

/// Animates a cast from a caller-provided stdin reader.
///
/// The reader is acquired only after the output passes preflight.
///
/// Supply the reader's file identity when available so the output cannot
/// overwrite the recording. The request must select `Source::Cast(Input::Stdin)`.
pub fn run_redirected_cast<B: BufRead>(
    request: Request,
    options: Options<'_>,
    fonts: impl FnOnce(&str) -> Result<FontOptions>,
    reader: impl FnOnce() -> B,
    identity: Option<Handle>,
) -> Result<()> {
    if !matches!(request.source, Source::Cast(Input::Stdin)) {
        return Err(anyhow::anyhow!("expected a redirected cast request").into());
    }
    ensure_distinct(&request.output, || identity)?;
    let recording = cast::parse(reader()).context("error reading cast from stdin")?;
    let title = request.title.clone();
    render(&recording, &request, options, title, fonts)
}

/// Captures the recording, renders it and writes the SVG.
fn render<F>(
    recording: &Recording,
    request: &Request,
    options: Options<'_>,
    title: Option<String>,
    fonts: F,
) -> Result<()>
where
    F: FnOnce(&str) -> Result<FontOptions>,
{
    let Options {
        appearance,
        env,
        timing,
    } = options;
    let capture = animation::capture(
        recording,
        &CaptureOptions {
            background: appearance.theme.bg.convert(),
            foreground: appearance.theme.fg.convert(),
            env,
            fps: timing.fps.into(),
            start_at: request.start_at,
        },
    )?;
    let playback = capture.playback(
        timing.max_idle.into(),
        timing.crossfade.into(),
        timing.fps.into(),
    )?;
    let options = appearance.paint(fonts(&capture.chars())?, title);
    super::render_to_output(&request.output, || {
        Ok(svg::animation::render_paint_playback(&playback, options)?)
    })
}

/// Returns the file name to use as the default window title.
fn default_title(input: &Input) -> Option<String> {
    let Input::File(path) = input else {
        return None;
    };
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests;
