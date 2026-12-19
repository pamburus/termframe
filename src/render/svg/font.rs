use std::{
    cmp::{max, min},
    collections::HashSet,
    ops::RangeInclusive,
};

use askama::Template;
use termwiz::cell::{CellAttributes, Intensity};

use super::{Result, resources::xml_text};
use crate::render::{FontFace, FontOptions, FontStyle, FontWeight, PaintOptions};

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
            font_family: xml_text(&face.family, "font family", "").into_owned(),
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
/// Determines the font weight and style based on cell attributes.
///
/// # Arguments
///
/// * `attrs` - A reference to the `CellAttributes` struct containing cell attributes.
/// * `opt` - A reference to the `Options` struct containing configuration settings.
///
/// # Returns
///
/// A tuple containing the font weight and style.
pub(super) fn font_params(attrs: &CellAttributes, opt: &PaintOptions) -> (FontWeight, FontStyle) {
    let weight = match attrs.intensity() {
        Intensity::Normal => opt.font.weights.normal,
        Intensity::Bold => opt.font.weights.bold,
        Intensity::Half => opt.font.weights.faint,
    };

    let style = if attrs.italic() {
        FontStyle::Italic
    } else {
        FontStyle::Normal
    };

    (weight, style)
}

/// Finds a matching font for a given character, weight, and style.
///
/// # Arguments
///
/// * `ch` - The character to find a matching font for.
/// * `weight` - The font weight.
/// * `style` - The font style.
/// * `opt` - A reference to the `Options` struct containing configuration settings.
///
/// # Returns
///
/// An `Option` containing the index of the matching font face, or `None` if no match is found.
pub(super) fn find_matching_font(
    ch: char,
    weight: FontWeight,
    style: FontStyle,
    opt: &PaintOptions,
) -> Option<usize> {
    for (i, font) in opt.font.faces.iter().enumerate().rev() {
        if match_font_face(font, Some(weight), Some(style), ch) {
            return Some(i);
        }
    }

    for (i, font) in opt.font.faces.iter().enumerate().rev() {
        if match_font_face(font, None, Some(style), ch) {
            return Some(i);
        }
    }

    for (i, font) in opt.font.faces.iter().enumerate().rev() {
        if match_font_face(font, None, None, ch) {
            return Some(i);
        }
    }

    None
}

// ---

/// Subdivides a cell cluster into subclusters based on font parameters.
///
/// # Arguments
///
/// * `line` - A reference to the `Line` struct containing the line of cells.
/// * `cluster` - A reference to the `CellCluster` struct containing the cell cluster.
/// * `opt` - A reference to the `Options` struct containing configuration settings.
///
/// # Returns
///
/// A `Subclusters` iterator for iterating over the subclusters.
/// Matches a font face based on weight, style, and character.
///
/// # Arguments
///
/// * `face` - The font face to match.
/// * `weight` - The font weight.
/// * `style` - The font style.
/// * `ch` - The character to match.
///
/// # Returns
///
/// `true` if the font face matches, `false` otherwise.
fn match_font_face(
    face: &FontFace,
    weight: Option<FontWeight>,
    style: Option<FontStyle>,
    ch: char,
) -> bool {
    if let Some(weight) = weight {
        let target: (u16, u16) = match weight {
            FontWeight::Normal => (400, 400),
            FontWeight::Bold => (600, 600),
            FontWeight::Fixed(w) => (w, w),
            FontWeight::Variable(min, max) => (min, max),
        };
        let target = RangeInclusive::new(target.0, target.1);

        let range = face.weight.range();
        let range = RangeInclusive::new(range.0, range.1);

        if range.intersection(&target).is_none() {
            return false;
        }
    }

    if let Some(style) = style
        && let Some(face_style) = &face.style
        && *face_style != style
    {
        return false;
    }

    face.chars.has_char(ch)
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

#[derive(Template)]
#[template(path = "styles/font-face.css")]
struct FontFaceStyle {
    font_family: String,
    font_weight: String,
    font_style: Option<String>,
    src_url: String,
    format: Option<&'static str>,
}

trait Intersection {
    /// Computes the intersection of two ranges.
    ///
    /// Returns `None` if the ranges do not overlap.
    fn intersection(&self, other: &Self) -> Option<Self>
    where
        Self: Sized;
}

impl<T> Intersection for RangeInclusive<T>
where
    T: Ord + Clone + Copy,
{
    fn intersection(&self, other: &Self) -> Option<Self>
    where
        Self: Sized,
    {
        let start = max(*self.start(), *other.start());
        let end = min(*self.end(), *other.end());

        if start <= end {
            Some(start..=end)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests;
