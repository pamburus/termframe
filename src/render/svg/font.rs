use std::collections::HashSet;

use askama::Template;

use crate::render::{
    FontOptions, FontStyle, FontWeight, Result,
    artwork::{font::css_family, resources::xml_text},
};

/// Collects the font faces used in the SVG representation.
///
/// # Arguments
///
/// * `font` - Font options shared by the document.
/// * `used_font_faces` - A `HashSet` containing the indices of the used font faces.
///
/// # Returns
///
/// A `Result` containing a vector of strings representing the font faces.
pub(crate) fn collect_font_faces(
    font: &FontOptions,
    used_font_faces: HashSet<usize>,
) -> Result<Vec<String>> {
    let faces = &font
        .faces
        .iter()
        .enumerate()
        .filter(|(i, _)| used_font_faces.contains(i))
        .map(|(_, face)| FontFaceStyle {
            font_family: css_family(&face.family).into_owned(),
            font_weight: match face.weight {
                FontWeight::Normal => "normal".into(),
                FontWeight::Bold => "bold".into(),
                FontWeight::Fixed(w) => w.to_string(),
                FontWeight::Variable(min, max) => {
                    format!("{min} {max}", min = f32::from(min), max = f32::from(max))
                }
            },
            font_style: face.style.map(|style| match style {
                FontStyle::Normal => "normal".into(),
                FontStyle::Italic => "italic".into(),
                FontStyle::Oblique => "oblique".into(),
            }),
            unicode_range: face.unicode_range.as_ref().map(|range| range.css()),
            src_url: xml_text(face.url.as_str(), "font url", "").into_owned(),
            format: face.format.map(|f| f.css()),
        })
        .collect::<Vec<_>>();

    faces
        .iter()
        .map(|face| {
            face.render()
                .map_err(Into::into)
                .map(|x| x.trim().to_owned())
        })
        .collect()
}
#[derive(Template)]
#[template(path = "styles/font-face.css")]
struct FontFaceStyle<'a> {
    unicode_range: Option<&'a str>,
    font_family: String,
    font_weight: String,
    font_style: Option<String>,
    src_url: String,
    format: Option<&'static str>,
}

#[cfg(test)]
mod tests;
