//! Source-pinned alpha.9 interfaces retired by the workflow refactor.
#![allow(dead_code)]

use std::{path::Path, rc::Rc};

use termframe::{
    animate::{self, Appearance, Input, Request, Source},
    cast::{self, Recording},
    cli::Opt,
    config::{Settings, mode::Mode, winstyle::Window},
    error::Result,
    output::Output,
    render::FontOptions,
    theme::Theme,
};

fn play(
    input: Input,
    appearance: Appearance,
    fonts: impl FnOnce(&str) -> Result<FontOptions>,
) -> Result<()> {
    let source = Source::Cast(input);
    animate::run(
        Request {
            source,
            output: Output::Stdout,
            title: None,
            start_at: 0.0,
        },
        appearance,
        fonts,
    )
}

fn play_file(
    path: &Path,
    appearance: Appearance,
    fonts: impl FnOnce(&str) -> Result<FontOptions>,
) -> Result<()> {
    play(Input::File(path.to_owned()), appearance, fonts)
}

fn play_redirected(
    appearance: Appearance,
    fonts: impl FnOnce(&str) -> Result<FontOptions>,
) -> Result<()> {
    play(Input::Stdin, appearance, fonts)
}

fn appearance(settings: Rc<Settings>, theme: Rc<Theme>, window: Window) -> Appearance {
    Appearance {
        settings,
        theme,
        window,
        mode: Mode::Dark,
    }
}

fn parse(path: &Path) -> anyhow::Result<Recording> {
    cast::parse_file(path)
}

fn cli(options: &Opt) -> Option<Request> {
    options.animation()
}

fn main() {}
