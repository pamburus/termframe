//! Captures and renders a still screenshot.

use std::{
    collections::HashMap,
    fs::{self, Permissions},
    io::{self, BufRead},
    path::Path,
    time::Duration,
};

use portable_pty::CommandBuilder;
use tempfile::Builder as TempFileBuilder;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use crate::{
    Convert,
    appearance::Appearance,
    command,
    config::{Dimension, DimensionWithInitial, Syntax},
    error::Result,
    font::TitleLayout,
    output::Output,
    render::{self, FontOptions, svg::SvgRenderer},
    syntax,
    term::{self, ScreenRef, Terminal},
};

/// Where the terminal input comes from.
pub enum Source<'a> {
    /// Buffered terminal input supplied by the caller.
    Redirected(&'a mut dyn BufRead),
    /// A command to run in a terminal.
    Command {
        /// Executable to run.
        program: &'a str,
        /// Arguments passed to the executable.
        args: &'a [String],
        /// Prompt to show before the command, if supplied.
        prompt: Option<&'a str>,
        /// Time limit for the command.
        timeout: Duration,
        /// Reports a command timeout after the partial screenshot is written.
        on_timeout: fn(term::Error),
    },
}

/// Input, dimensions and destination for a still screenshot.
///
/// Each axis uses the request's configured initial size or derives one from
/// its bounds. Flexible dimensions fit the captured content within those bounds.
pub struct Request<'a> {
    /// Terminal input.
    pub source: Source<'a>,
    /// Requested width in columns.
    pub width: DimensionWithInitial<u16>,
    /// Requested height in rows.
    pub height: DimensionWithInitial<u16>,
    /// Optional window title.
    pub title: Option<String>,
    /// Destination for the screenshot.
    pub output: Output,
}

/// Appearance and terminal policy for a still screenshot.
pub struct Options {
    pub appearance: Appearance,
    pub env: HashMap<String, String>,
    pub syntax: Syntax,
}

/// Captures terminal input and writes a still SVG.
///
/// The font provider receives the displayed terminal text and a title layout callback, if enabled.
pub fn run(
    request: Request<'_>,
    options: Options,
    fonts: impl FnOnce(&str, Option<TitleLayout<'_>>) -> Result<FontOptions>,
) -> Result<()> {
    run_with(
        request,
        options,
        fonts,
        |appearance, title, fonts, screen| {
            let paint = appearance.paint(fonts, title);
            Ok(SvgRenderer::from(paint).render_screen(screen)?.into_bytes())
        },
        |output, bytes| Ok(super::write_bytes(output.open()?, bytes)?),
    )
}

/// Captures terminal input and writes a still PNG to stdout or atomically replaces a file.
///
/// Concurrent exports to the same regular file publish whole images. Keep the
/// destination directory and the destination entry's type stable during replacement.
/// The font callback receives displayed characters and a title layout callback, when present
/// and the configured window is enabled.
pub fn run_png(
    request: Request<'_>,
    options: Options,
    fonts: impl FnOnce(&str, Option<TitleLayout<'_>>) -> Result<crate::font::RasterFonts>,
    png: render::png::Options,
) -> Result<()> {
    if let Output::File(path) = &request.output {
        check_png_destination(path)?;
    }
    run_with(
        request,
        options,
        fonts,
        |appearance, title, fonts, screen| {
            let (options, data) = fonts.into_parts();
            Ok(png.render(appearance.paint(options, title), data, screen)?)
        },
        |output, bytes| match output {
            Output::Stdout => Ok(super::write_bytes(output.open()?, bytes)?),
            Output::File(path) => Ok(write_png(&path, bytes)?),
        },
    )
}

fn run_with<F>(
    request: Request<'_>,
    options: Options,
    fonts: impl FnOnce(&str, Option<TitleLayout<'_>>) -> Result<F>,
    encode: impl FnOnce(Appearance, Option<String>, F, ScreenRef<'_>) -> Result<Vec<u8>>,
    publish: impl FnOnce(Output, &[u8]) -> Result<()>,
) -> Result<()> {
    let Options {
        appearance,
        env,
        syntax,
    } = options;
    let Request {
        source,
        width,
        height,
        title,
        output,
    } = request;

    let mut terminal = Terminal::new(term::Options {
        cols: Some(initial_size(width, 240)),
        rows: Some(initial_size(height, 1024)),
        background: Some(appearance.theme.bg.convert()),
        foreground: Some(appearance.theme.fg.convert()),
        env,
    });

    let mut notice = None;
    let title = match source {
        Source::Redirected(reader) => {
            terminal.feed(reader, io::sink())?;
            title
        }
        Source::Command {
            program,
            args,
            prompt,
            timeout,
            on_timeout,
        } => {
            if let Some(prompt) = prompt {
                let theme: Option<syntax::Theme> = syntax
                    .theme
                    .as_ref()
                    .map(|t| t.resolve(appearance.mode))
                    .filter(|&name| !matches!(name, "-" | ""))
                    .map(|name| name.parse())
                    .transpose()
                    .map_err(|e: syntax::ThemeParseError| anyhow::anyhow!(e))?;
                if let Some(theme) = &theme {
                    log::debug!(target: "termframe", "use syntax theme {:?}", theme.display_name());
                }
                let command = command::to_terminal(prompt, program, args, theme);
                terminal.feed(io::Cursor::new(command), io::sink())?;
            }
            let mut command = CommandBuilder::new(program);
            command.args(args);
            match terminal.run(command, Some(timeout)) {
                Ok(()) => {}
                Err(error @ term::Error::Timeout { .. }) => notice = Some((on_timeout, error)),
                Err(error) => return Err(error.into()),
            }
            title.or_else(|| command::to_title(Some(program), args))
        }
    };

    let mut resized = false;
    let width = if matches!(width.current, Dimension::Fixed(_)) {
        terminal.surface().dimensions().0 as u16
    } else {
        let recommended = terminal.recommended_width();
        log::info!(target: "termframe", "recommended terminal width: {recommended}");
        width.fit(recommended)
    };
    if terminal.surface().dimensions().0 as u16 != width {
        terminal.set_width(width);
        resized = true;
    }
    let height = if matches!(height.current, Dimension::Fixed(_)) {
        terminal.surface().dimensions().1 as u16
    } else {
        let recommended = terminal.recommended_height();
        log::info!(target: "termframe", "recommended terminal height: {recommended}");
        height.fit(recommended)
    };
    if terminal.surface().dimensions().1 as u16 != height {
        resized = true;
    }
    terminal.set_height(height);
    if resized {
        log::info!(target: "termframe", "resized terminal to {width}x{height}");
    }

    let screen = terminal.screen();
    let content = screen.surface.screen_chars_to_string();
    let window_title = appearance.visible_title(title.as_deref());
    let fit = |text: &str, size, advance| {
        render::fit_window_title(
            &appearance.drawing,
            &appearance.window,
            width as usize,
            size,
            advance,
            text,
        )
    };
    let fonts = fonts(
        &content,
        window_title.map(|text| TitleLayout { text, fit: &fit }),
    )?;
    let bytes = encode(appearance, title, fonts, screen)?;
    publish(output, &bytes)?;
    if let Some((report, error)) = notice {
        report(error);
    }
    Ok(())
}

fn write_png(path: &Path, bytes: &[u8]) -> io::Result<()> {
    publish_png(
        || check_png_destination(path),
        || stage_png(path),
        bytes,
        |(file, _directory), permissions| {
            if let Some(permissions) = permissions {
                file.as_file().set_permissions(permissions)?;
            }
            file.persist(path)?;
            Ok(())
        },
    )
}

fn publish_png<W: io::Write, D>(
    mut check: impl FnMut() -> io::Result<Option<Permissions>>,
    stage: impl FnOnce() -> io::Result<(W, D)>,
    bytes: &[u8],
    persist: impl FnOnce((W, D), Option<Permissions>) -> io::Result<()>,
) -> io::Result<()> {
    check()?;
    let mut staging = stage()?;
    super::write_bytes(&mut staging.0, bytes)?;
    persist(staging, check()?)
}

fn stage_png(path: &Path) -> io::Result<(tempfile::NamedTempFile, tempfile::TempDir)> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    // Stage on the destination filesystem. On Unix, restrict the directory
    // while allowing the file to inherit the normal umask for a new output.
    let mut directory_builder = TempFileBuilder::new();
    #[cfg(unix)]
    directory_builder.permissions(Permissions::from_mode(0o700));
    let staging_directory = directory_builder
        .prefix(".termframe-")
        .tempdir_in(parent.unwrap_or(Path::new(".")))?;
    #[cfg(unix)]
    fs::set_permissions(staging_directory.path(), Permissions::from_mode(0o700))?;
    let mut staging = TempFileBuilder::new();
    #[cfg(unix)]
    staging.permissions(Permissions::from_mode(0o666));
    let file = staging
        .prefix("image-")
        .tempfile_in(staging_directory.path())?;
    Ok((file, staging_directory))
}

// Returns the permissions to apply when replacing a regular file.
fn check_png_destination(path: &Path) -> io::Result<Option<Permissions>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(Some(metadata.permissions())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("PNG destination is not a regular file: {}", path.display()),
        )),
    }
}

fn initial_size(dimension: DimensionWithInitial<u16>, fallback: u16) -> u16 {
    dimension.initial_or(
        dimension
            .min()
            .or_else(|| dimension.max())
            .unwrap_or(fallback),
    )
}

#[cfg(test)]
mod tests;
