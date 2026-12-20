//! Compiled examples for callers migrating the animation workflow.
#![allow(dead_code)]

use std::{
    fs::File,
    io::{self, BufReader, Write},
    path::Path,
    rc::Rc,
};

use termframe::{
    animate::{self, Appearance, LiveRecorder, Notices, Options, Request},
    cast::{self, Recorded, Recording},
    config::{Settings, mode::Mode, winstyle::Window},
    error::Result,
    output::Output,
    render::FontOptions,
    theme::Theme,
};

fn options<'a>(
    settings: &'a Settings,
    theme: Rc<Theme>,
    window: Window,
    mode: Mode,
) -> termframe::app::animate::Options<'a> {
    Options {
        appearance: Appearance {
            drawing: settings.into(),
            theme,
            window,
            mode,
        },
        env: &settings.env,
        timing: settings.animation,
    }
}

fn request(output: Output, title: Option<String>, start_at: f64) -> Request {
    Request {
        output,
        title,
        start_at,
    }
}

fn play_file(
    input: &Path,
    request: Request,
    options: Options<'_>,
    fonts: impl FnOnce(&str) -> Result<FontOptions>,
) -> Result<()> {
    animate::run_file_cast(input, request, options, fonts)
}

fn play_redirected(
    input: File,
    request: Request,
    options: Options<'_>,
    fonts: impl FnOnce(&str) -> Result<FontOptions>,
) -> Result<()> {
    let identity = same_file::Handle::from_file(input.try_clone()?)?;
    animate::run_redirected_cast(
        request,
        options,
        fonts,
        || BufReader::new(input),
        Some(identity),
    )
}

fn parse_file(path: &Path) -> anyhow::Result<Recording> {
    cast::parse(BufReader::new(File::open(path)?))
}

fn record(
    command: Option<&str>,
    request: Request,
    options: Options<'_>,
    fonts: impl FnOnce(&str) -> Result<FontOptions>,
) -> Result<()> {
    animate::record(command, request, options, fonts, stderr_notices())
}

fn record_with(
    command: Option<&str>,
    request: Request,
    options: Options<'_>,
    fonts: impl FnOnce(&str) -> Result<FontOptions>,
    callback: impl FnOnce(Option<&str>, Box<dyn FnOnce() + Send>) -> anyhow::Result<Recorded>,
) -> Result<()> {
    let recorder = LiveRecorder::new(callback, stderr_notices()).with_backend("custom");
    animate::record_with(command, request, options, fonts, recorder)
}

fn stderr_notices() -> Notices {
    Notices::write(|message| {
        let _ = writeln!(io::stderr().lock(), "{message}");
    })
}
