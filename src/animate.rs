//! Turns an asciicast or a live terminal session into an animated SVG.

// std imports
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc,
    thread,
    time::Duration,
};

// third-party imports
use anyhow::{Context, anyhow};
use same_file::Handle;

// local imports
use crate::Convert;
use crate::{
    animation::{self, CaptureOptions},
    cast::{self, Recording},
    config::{Settings, mode::Mode, winstyle::Window},
    error::{Error, Result},
    output::Output,
    render::{self, FontOptions, svg::animation as svg},
    theme::Theme,
};

/// The recording to animate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// An asciicast read from the input.
    Cast(Input),
    /// A live session of `command`, or of the user's shell, recorded until it ends.
    Record {
        /// The command line to record.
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

/// The appearance shared with still screenshots.
pub struct Appearance {
    /// Application settings, including the animation settings.
    pub settings: Rc<Settings>,
    /// Resolved theme.
    pub theme: Rc<Theme>,
    /// Window style.
    pub window: Window,
    /// Appearance mode.
    pub mode: Mode,
}

/// Animates the requested recording and writes the SVG to the output.
///
/// The fonts are prepared by `fonts` from the characters that the animation shows.
/// A live session cannot be repeated, so one that cannot be rendered is saved as an asciicast.
/// The built-in live recorder requires exclusive use of the terminal. On Unix, the
/// host process group must stay in the foreground when using a controlling terminal.
pub fn run<F>(request: Request, appearance: Appearance, fonts: F) -> Result<()>
where
    F: FnOnce(&str) -> Result<FontOptions>,
{
    run_with_recorder(request, appearance, fonts, Some("asciinema"), cast::record)
}

/// Animates a recording using a caller-provided live recorder.
///
/// Supply a backend name to include it in the start and end notices.
pub fn run_with_recorder<F, R>(
    request: Request,
    appearance: Appearance,
    fonts: F,
    backend: Option<&str>,
    record: R,
) -> Result<()>
where
    F: FnOnce(&str) -> Result<FontOptions>,
    R: FnOnce(Option<&str>, Box<dyn FnOnce() + Send>) -> anyhow::Result<cast::Recorded>,
{
    let title = request.title.clone();
    match &request.source {
        Source::Cast(input) => {
            ensure_distinct(input, &request.output)?;
            let recording = read(input)?;
            let title = title.or_else(|| default_title(input));
            render(&recording, &request, appearance, title, fonts)
        }
        Source::Record { command } => {
            let backend = backend.map_or_else(String::new, |name| format!(" with {name}"));
            let cast::Recorded { recording, cast } = record(
                command.as_deref(),
                Box::new(announcement(
                    command.as_deref(),
                    &request.output,
                    backend.clone(),
                )),
            )?;
            let (written, wait_for_result) = mpsc::channel();
            let (done, wait_for_notice) = mpsc::channel();
            let output = request.output.to_string();
            // Keep stderr off the render path, since a reader can stop draining it.
            let notice = thread::Builder::new().spawn(move || {
                write_notice(format_args!(
                    "::: Ended termframe recording session{backend}"
                ));
                if wait_for_result.recv().is_ok() {
                    write_notice(format_args!("::: SVG written to {output}"));
                }
                let _ = done.send(());
            });
            let title = title.or_else(|| command.clone());
            let result = recording
                .map_err(Error::from)
                .and_then(|recording| render(&recording, &request, appearance, title, fonts));
            if result.is_ok() {
                let _ = written.send(());
            }
            drop(written);
            if notice.is_ok() {
                let _ = wait_for_notice.recv_timeout(Duration::from_millis(50));
            }
            match result {
                Err(error) if !cast.is_empty() => Err(rescue(error, &cast)),
                result => result,
            }
        }
    }
}

/// Captures the recording, renders it and writes the SVG.
fn render<F>(
    recording: &Recording,
    request: &Request,
    appearance: Appearance,
    title: Option<String>,
    fonts: F,
) -> Result<()>
where
    F: FnOnce(&str) -> Result<FontOptions>,
{
    let settings = &appearance.settings.animation;
    let capture = animation::capture(
        recording,
        &CaptureOptions {
            background: appearance.theme.bg.convert(),
            foreground: appearance.theme.fg.convert(),
            env: &appearance.settings.env,
            fps: settings.fps,
            start_at: request.start_at,
        },
    )?;
    let timing = svg::Timing {
        durations: capture.durations(*settings.max_idle),
        crossfade: settings.crossfade.seconds(settings.fps),
    };
    let options = render::Options {
        font: fonts(&capture.chars())?,
        settings: appearance.settings.clone(),
        theme: appearance.theme,
        window: appearance.window,
        mode: appearance.mode,
        title,
        background: None,
        foreground: None,
    };
    let document = svg::render(&capture, &timing, &options)?;
    Ok(write_svg(request.output.open()?, document.as_bytes())?)
}

fn write_svg(mut output: impl Write, document: &[u8]) -> io::Result<()> {
    output.write_all(document)?;
    output.flush()
}

/// Reads an asciicast from the input.
fn read(input: &Input) -> Result<Recording> {
    Ok(match input {
        Input::Stdin => cast::parse(io::stdin().lock()).context("error reading cast from stdin")?,
        Input::File(path) => cast::parse_file(path)?,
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

/// Returns the notice printed once the recording session has started.
fn announcement(
    command: Option<&str>,
    output: &Output,
    backend: String,
) -> impl FnOnce() + Send + 'static {
    let output = output.to_string();
    let instructions = if command.is_some() {
        "The SVG will be rendered when the command exits"
    } else {
        "The SVG will be rendered when the session ends; in a shell, press Ctrl+D or type 'exit'"
    };
    move || {
        write_notice(format_args!(
            "::: Started termframe recording session{backend}\n::: SVG output: {output}\n::: {instructions}"
        ));
    }
}

/// Writes from a notice worker without holding the lock used by diagnostics.
#[cfg(unix)]
fn write_notice(message: std::fmt::Arguments<'_>) {
    use std::os::fd::AsFd;

    let _ = io::stderr()
        .as_fd()
        .try_clone_to_owned()
        .and_then(|fd| std::fs::File::from(fd).write_all(format!("{message}\n").as_bytes()));
}

#[cfg(not(unix))]
fn write_notice(message: std::fmt::Arguments<'_>) {
    let _ = writeln!(io::stderr().lock(), "{message}");
}

/// Saves the recorded session, so that it can be rendered again, and reports it with the error.
fn rescue(error: Error, cast: &[u8]) -> Error {
    match cast::save(cast) {
        Ok(saved) => Error::RecordingNotRendered {
            error: Box::new(error),
            saved,
        },
        Err(save_error) => {
            log::warn!("failed to save the recording: {save_error:#}");
            error
        }
    }
}

#[cfg(test)]
mod tests;
