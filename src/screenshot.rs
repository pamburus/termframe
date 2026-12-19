//! Captures and renders a still screenshot.

use std::{
    io::{self, BufRead},
    time::Duration,
};

use portable_pty::CommandBuilder;

use termframe::{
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

pub(super) enum Source<'a> {
    Redirected(&'a mut dyn BufRead),
    Command {
        program: &'a str,
        args: &'a [String],
        prompt: Option<&'a str>,
        timeout: Duration,
    },
}

pub(super) struct Request<'a> {
    pub source: Source<'a>,
    pub width: DimensionWithInitial<u16>,
    pub height: DimensionWithInitial<u16>,
    pub title: Option<String>,
    pub output: Output,
}

pub(super) fn run(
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
        cols: Some(
            settings
                .terminal
                .width
                .initial_or(width.min().or_else(|| width.max()).unwrap_or(240)),
        ),
        rows: Some(
            settings
                .terminal
                .height
                .initial_or(height.min().or_else(|| height.max()).unwrap_or(1024)),
        ),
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
    renderer.render(terminal.surface(), &mut output.open()?)?;

    Ok(())
}
