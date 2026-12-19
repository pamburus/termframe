//! Turns an asciicast or a live terminal session into an animated SVG.

// std imports
use std::{
    collections::HashMap,
    fs::File,
    io::{self, BufReader},
    path::{Path, PathBuf},
};

// third-party imports
use anyhow::{Context, anyhow};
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

/// Where an asciicast is read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// The standard input.
    Stdin,
    /// A file.
    File(PathBuf),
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
    let title = request.title.clone();
    let render = |recording: &Recording, title| render(recording, &request, options, title, fonts);
    match &request.source {
        Source::Cast(input) => {
            ensure_distinct(input, &request.output)?;
            let recording = read(input)?;
            let title = title.or_else(|| default_title(input));
            render(&recording, title)
        }
        Source::Record { command } => {
            let title = title.or_else(|| command.clone());
            recorder.run(command.as_deref(), &request.output, |recording| {
                render(recording, title)
            })
        }
    }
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

/// Reads an asciicast from the input.
fn read(input: &Input) -> Result<Recording> {
    Ok(match input {
        Input::Stdin => cast::parse(io::stdin().lock()).context("error reading cast from stdin")?,
        Input::File(path) => {
            let file =
                File::open(path).with_context(|| format!("error opening {}", path.display()))?;
            cast::parse(BufReader::new(file))
                .with_context(|| format!("error reading {}", path.display()))?
        }
    })
}

/// Refuses an output that is the asciicast being read.
///
/// Writing the SVG truncates the output first, so it must not be the recording being read,
/// whether that is named by its path or given on stdin.
/// Only regular files are opened for the comparison: opening a named pipe blocks.
fn ensure_distinct(input: &Input, output: &Output) -> Result<()> {
    let Output::File(output) = output else {
        return Ok(());
    };
    let is_file = |path: &Path| std::fs::metadata(path).is_ok_and(|m| m.is_file());
    let input = || match input {
        Input::Stdin => Handle::stdin().ok(),
        Input::File(path) => is_file(path)
            .then(|| Handle::from_path(path).ok())
            .flatten(),
    };
    if is_file(output)
        && let Some(input) = input()
        && Handle::from_path(output).is_ok_and(|output| output == input)
    {
        return Err(anyhow!(
            "the output {} is the cast being rendered; choose another output file",
            output.display()
        )
        .into());
    }
    Ok(())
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
