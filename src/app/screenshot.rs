//! Captures and renders a still screenshot.

use std::{
    io::{self, BufRead},
    time::Duration,
};

use portable_pty::CommandBuilder;

use crate::{
    Convert,
    appearance::Appearance,
    command,
    config::{Dimension, DimensionWithInitial},
    error::Result,
    output::Output,
    render::{self, svg::SvgRenderer},
    syntax,
    term::{self, Terminal},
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
    /// Destination for the SVG.
    pub output: Output,
}

/// Captures terminal input and writes a still SVG.
///
/// The caller prepares fonts from the displayed characters passed to `fonts`.
pub fn run(
    request: Request<'_>,
    appearance: Appearance,
    fonts: impl FnOnce(&str) -> Result<render::FontOptions>,
) -> Result<()> {
    let Request {
        source,
        width,
        height,
        title,
        output,
    } = request;
    let Appearance {
        settings,
        theme,
        window,
        mode,
    } = appearance;

    let mut terminal = Terminal::new(term::Options {
        cols: Some(initial_size(width, 240)),
        rows: Some(initial_size(height, 1024)),
        background: Some(theme.bg.convert()),
        foreground: Some(theme.fg.convert()),
        env: settings.env.clone(),
    });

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
        } => {
            if let Some(prompt) = prompt {
                let theme: Option<syntax::Theme> = settings
                    .syntax
                    .theme
                    .as_ref()
                    .map(|t| t.resolve(mode))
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
            terminal.run(command, Some(timeout))?;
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

    let content = terminal.surface().screen_chars_to_string();

    let options = render::Options {
        settings,
        font: fonts(&content)?,
        theme,
        window,
        title,
        mode,
        background: Some(terminal.background().convert()),
        foreground: Some(terminal.foreground().convert()),
    };

    let renderer = SvgRenderer::new(options);
    super::render_to_output(
        &output,
        || Ok(renderer.render_document(terminal.surface())?),
    )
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
