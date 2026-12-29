use termwiz::cell::{CellAttributes, Intensity};

use crate::render::{FontOptions, FontStyle, FontWeight};

/// Determines the font weight and style based on cell attributes.
///
/// # Arguments
///
/// * `attrs` - A reference to the `CellAttributes` struct containing cell attributes.
/// * `font_options` - The prepared fonts and configured weights.
///
/// # Returns
///
/// A tuple containing the font weight and style.
pub(super) fn font_params(
    attrs: &CellAttributes,
    font_options: &FontOptions,
) -> (FontWeight, FontStyle) {
    let weight = match attrs.intensity() {
        Intensity::Normal => font_options.weights.normal,
        Intensity::Bold => font_options.weights.bold,
        Intensity::Half => font_options.weights.faint,
    };

    let style = if attrs.italic() {
        FontStyle::Italic
    } else {
        FontStyle::Normal
    };

    (weight, style)
}

/// Converts a font weight to an SVG-compatible string.
///
/// # Arguments
///
/// * `weight` - The font weight.
///
/// # Returns
///
/// The SVG-compatible string representation of the font weight.
pub(super) fn svg_weight(weight: FontWeight) -> String {
    match weight {
        FontWeight::Normal => "normal".into(),
        FontWeight::Bold => "bold".into(),
        FontWeight::Fixed(w) => w.to_string(),
        FontWeight::Variable(_, max) => max.to_string(),
    }
}

/// Quotes a family whose name would otherwise be parsed as CSS syntax.
pub(in crate::render) fn css_family(name: &str) -> std::borrow::Cow<'_, str> {
    use std::fmt::Write;

    let name = super::resources::xml_text(name, "font family", "");
    const CSS_KEYWORDS: [&str; 6] = [
        "default",
        "inherit",
        "initial",
        "revert",
        "revert-layer",
        "unset",
    ];
    if !CSS_KEYWORDS
        .iter()
        .any(|word| name.eq_ignore_ascii_case(word))
        && name == name.trim()
        && name.split(' ').all(|word| {
            word.starts_with(|ch: char| ch.is_alphabetic() || ch == '_')
                && word
                    .chars()
                    .all(|ch| ch.is_alphanumeric() || matches!(ch, '-' | '_'))
        })
    {
        return name;
    }

    let mut quoted = String::from("'");
    for ch in name.chars() {
        if ch.is_control() || matches!(ch, '\\' | '\'' | '"' | '<' | '>' | '&') {
            write!(quoted, "\\{:x} ", u32::from(ch)).unwrap();
        } else {
            quoted.push(ch);
        }
    }
    quoted.push('\'');
    quoted.into()
}

pub(super) fn css_family_list<'a>(families: impl IntoIterator<Item = &'a String>) -> String {
    families
        .into_iter()
        .map(|family| css_family(family))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests;
