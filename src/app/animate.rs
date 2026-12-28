//! Turns an asciicast or a live terminal session into an animated SVG.

// std imports
use std::{collections::HashMap, io::BufRead, path::Path};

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

use super::input::{ensure_distinct, regular_file_handle, with_file};

mod live;
pub use live::{LiveRecorder, Notices};

/// Resolved appearance for animation.
pub use crate::appearance::Appearance;

/// Output and playback parameters for animation.
pub struct Request {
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

/// Records a live session and writes its animated SVG.
///
/// The fonts are prepared by `fonts` from the characters that the animation shows.
/// A live session cannot be repeated, so one that cannot be rendered is saved as an asciicast.
/// The built-in live recorder requires exclusive use of the terminal. On Unix, the
/// host process group must stay in the foreground when using a controlling terminal.
pub fn record<'a, F>(
    command: Option<&str>,
    request: Request,
    options: Options<'a>,
    fonts: F,
    notices: Notices,
) -> Result<()>
where
    F: FnOnce(&str) -> Result<FontOptions>,
{
    record_with(
        command,
        request,
        options,
        fonts,
        LiveRecorder::new(cast::record, notices).with_backend("asciinema"),
    )
}

/// Records and animates a live session using a caller-provided recorder.
///
/// The recorder callback receives the supplied command line unchanged.
pub fn record_with<'a, F, R>(
    command: Option<&str>,
    request: Request,
    options: Options<'a>,
    fonts: F,
    recorder: LiveRecorder<R>,
) -> Result<()>
where
    F: FnOnce(&str) -> Result<FontOptions>,
    R: FnOnce(Option<&str>, Box<dyn FnOnce() + Send>) -> anyhow::Result<cast::Recorded>,
{
    let title = request.title.clone().or_else(|| command.map(str::to_owned));
    recorder.run(command, &request.output, |recording| {
        render(recording, &request, options, title, fonts)
    })
}

/// Animates a cast read from a file.
pub fn run_file_cast(
    path: &Path,
    request: Request,
    options: Options<'_>,
    fonts: impl FnOnce(&str) -> Result<FontOptions>,
) -> Result<()> {
    ensure_distinct(&request.output, || regular_file_handle(path))?;
    let recording = with_file(path, cast::parse)?;
    let title = request.title.clone().or_else(|| default_title(path));
    render(&recording, &request, options, title, fonts)
}

/// Animates a cast from a caller-provided stdin reader.
///
/// The reader is acquired only after the output passes preflight.
///
/// Supply the reader's file identity when available so the output cannot
/// overwrite the recording.
pub fn run_redirected_cast<B: BufRead>(
    request: Request,
    options: Options<'_>,
    fonts: impl FnOnce(&str) -> Result<FontOptions>,
    reader: impl FnOnce() -> B,
    identity: Option<Handle>,
) -> Result<()> {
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
            max_capture_bytes: timing.max_capture_size.bytes(),
        },
    )?;
    let playback = capture.playback(
        timing.max_idle.into(),
        timing.crossfade.into(),
        timing.fps.into(),
    )?;
    let options = appearance.paint(fonts(&capture.chars())?, title);
    super::render_to_output(
        || request.output.open(),
        || Ok(svg::animation::render_paint_playback(&playback, options)?),
    )
}

/// Returns the file name to use as the default window title.
fn default_title(path: &Path) -> Option<String> {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests;
