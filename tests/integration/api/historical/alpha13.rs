//! Additional post-#980 caller using the alpha.13 recorder entry point.
#![allow(dead_code)]

mod alpha9;

use termframe::{
    animate::{self, Request, Source},
    appearance::Appearance,
    cast::Recorded,
    error::Result,
    output::Output,
    render::FontOptions,
};

fn record(
    appearance: Appearance,
    fonts: impl FnOnce(&str) -> Result<FontOptions>,
    recorder: impl FnOnce(Option<&str>, Box<dyn FnOnce() + Send>) -> anyhow::Result<Recorded>,
) -> Result<()> {
    animate::run_with_recorder(
        Request {
            source: Source::Record { command: None },
            output: Output::Stdout,
            title: None,
            start_at: 0.0,
        },
        appearance,
        fonts,
        Some("custom"),
        recorder,
    )
}

fn main() {}
