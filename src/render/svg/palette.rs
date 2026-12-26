use askama::Template;

use crate::render::{Result, artwork::screen::TERMINAL_CLASS};

pub(super) fn stylesheet(class: Option<&str>, vars: Vec<(String, String)>) -> Result<String> {
    if vars.is_empty() {
        return Ok(String::new());
    }
    let name = match class {
        Some(class) => format!("{class} .{TERMINAL_CLASS}"),
        None => TERMINAL_CLASS.into(),
    };
    Ok(PaletteStyle { name, vars }.render()?)
}

#[derive(Template)]
#[template(path = "styles/theme.css")]
struct PaletteStyle {
    name: String,
    vars: Vec<(String, String)>,
}
