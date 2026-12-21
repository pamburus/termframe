//! Application workflows for rendering terminal sessions.

pub mod animate;
mod input;
pub mod screenshot;

use std::io::{self, Write};

use crate::{error::Result, output::Output};

// A write or flush failure can still leave partial output.
fn render_to_output(output: &Output, render: impl FnOnce() -> Result<String>) -> Result<()> {
    let document = render()?;
    Ok(write_document(output, &document)?)
}

fn write_document(output: &Output, document: &str) -> io::Result<()> {
    write_bytes(output.open()?, document.as_bytes())
}

fn write_bytes(mut output: impl Write, document: &[u8]) -> io::Result<()> {
    output.write_all(document)?;
    output.flush()
}

#[cfg(test)]
mod tests;
