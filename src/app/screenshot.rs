//! Captures and renders a still screenshot.

use std::{
    collections::HashMap,
    io::{self, BufRead},
    time::Duration,
};

use portable_pty::CommandBuilder;

use crate::{
    Convert,
    appearance::Appearance,
    command,
    config::{Dimension, DimensionWithInitial, Syntax},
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

/// Appearance and terminal policy for a still screenshot.
pub struct Options {
    pub appearance: Appearance,
    pub env: HashMap<String, String>,
    pub syntax: Syntax,
}

/// Captures terminal input and writes a still SVG.
///
/// The caller prepares fonts from the displayed characters passed to `fonts`.
pub fn run(
    request: Request<'_>,
    options: Options,
    fonts: impl FnOnce(&str) -> Result<render::FontOptions>,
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

    let renderer = SvgRenderer::from(appearance.paint(fonts(&content)?, title));
    super::render_to_output(&output, || Ok(renderer.render_screen(terminal.screen())?))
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
