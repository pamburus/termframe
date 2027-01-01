use indexmap::IndexSet;

use crate::config;

use super::{FontFace, FontOptions, FontStyle, FontWeight};

pub(crate) type FontMatcher = fn(char, FontWeight, FontStyle, &FontOptions) -> Option<usize>;

/// Recordings historically match style and weight across all faces before
/// relaxing weight, then style. Their named bold weight maps to 600.
pub(crate) fn match_style_first(
    ch: char,
    weight: FontWeight,
    style: FontStyle,
    fonts: &FontOptions,
) -> Option<usize> {
    let range = |weight: FontWeight| match weight {
        FontWeight::Bold => (600, 600),
        other => other.range(),
    };
    let (low, high) = range(weight);
    fonts
        .faces
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, face)| face.chars.has_char(ch))
        .min_by_key(|(_, face)| {
            let (min, max) = range(face.weight);
            if face.style.is_some_and(|value| value != style) {
                2
            } else if min > high || max < low {
                1
            } else {
                0
            }
        })
        .map(|(index, _)| index)
}

/// Finds a matching font for a given character, weight, and style.
///
/// # Arguments
///
/// * `ch` - The character to find a matching font for.
/// * `weight` - The font weight.
/// * `style` - The font style.
/// * `font_options` - The prepared fonts and configured weights.
///
/// # Returns
///
/// An `Option` containing the index of the matching font face, or `None` if no match is found.
pub(crate) fn find_matching_font(
    ch: char,
    weight: FontWeight,
    style: FontStyle,
    font_options: &FontOptions,
) -> Option<usize> {
    find_matching_font_in(ch, weight, style, font_options, &font_options.family)
}

pub(crate) fn find_matching_font_in(
    ch: char,
    weight: FontWeight,
    style: FontStyle,
    font_options: &FontOptions,
    families: &[String],
) -> Option<usize> {
    families.iter().find_map(|family| {
        find_matching_face(family, weight, style, font_options, |_, face| {
            face.chars.has_char(ch)
        })
    })
}

fn find_matching_face(
    family: &str,
    weight: FontWeight,
    style: FontStyle,
    fonts: &FontOptions,
    mut covers: impl FnMut(usize, &FontFace) -> bool,
) -> Option<usize> {
    fonts
        .faces
        .iter()
        .enumerate()
        .rev()
        .filter(|(index, face)| face.family == family && covers(*index, face))
        .min_by_key(|(_, face)| {
            (
                face.style.is_some_and(|face_style| face_style != style),
                weight_rank(weight, face.weight),
            )
        })
        .map(|(index, _)| index)
}

/// CSS selects a face before checking glyph coverage. A better or tied face
/// in the same family can therefore hide an otherwise usable glyph.
/// Consider all configured variants, since another frame can emit them.
pub(crate) fn family_covers_glyph(
    fonts: &FontOptions,
    matched: usize,
    ch: char,
    weight: FontWeight,
    style: FontStyle,
) -> bool {
    let selected = &fonts.faces[matched];
    // SVG writes the upper endpoint for a variable text weight.
    let request = FontWeight::Fixed(weight.range().1);
    let rank = |face: &FontFace| {
        let candidate = face.style.unwrap_or(FontStyle::Normal);
        // Terminal text requests normal or italic. Oblique is the next choice for either.
        (
            candidate != style,
            candidate != FontStyle::Oblique,
            weight_rank(request, face.weight),
        )
    };
    let selected_rank = rank(selected);
    fonts.faces.iter().enumerate().all(|(i, face)| {
        i == matched
            || !unicase::eq(&face.family, &selected.family)
            || rank(face) > selected_rank
            || (face.url.starts_with("data:") && face.chars.has_char(ch))
    })
}

/// CSS weight matching within a family, with overlapping ranges first.
fn weight_rank(request: FontWeight, candidate: FontWeight) -> (u8, u16) {
    let (low, high) = request.range();
    let (min, max) = candidate.range();
    if low <= max && min <= high {
        return (0, 0);
    }
    if (400..=500).contains(&low) {
        if min > high && min <= 500 {
            (1, min - high)
        } else if max < low {
            (2, low - max)
        } else {
            (3, min - high)
        }
    } else if max < low {
        (if low < 400 { 1 } else { 2 }, low - max)
    } else {
        (if low < 400 { 2 } else { 1 }, min - high)
    }
}

/// Expands configured fallbacks immediately after their parent family.
pub fn family_stack(families: &[String], fonts: &[config::FontFace]) -> Vec<String> {
    let mut stack = IndexSet::new();
    let mut pending = Vec::new();
    for family in families {
        pending.push(family);
        while let Some(family) = pending.pop() {
            if stack.insert(family.clone()) {
                pending.extend(
                    fonts
                        .iter()
                        .rev()
                        .filter(|font| &font.family == family)
                        .filter_map(|font| font.fallback.as_ref())
                        .map(|fallback| &fallback.family)
                        .filter(|family| !families.contains(family)),
                );
            }
        }
    }
    stack.into_iter().collect()
}

pub(crate) enum ResolvedFace<T> {
    Configured(usize),
    System(T),
    Replacement(usize),
}

/// Resolves one cluster in family order, reserving a configured replacement glyph.
pub(crate) fn resolve_face<T>(
    families: impl Iterator<Item = impl AsRef<str>>,
    (weight, style): (FontWeight, FontStyle),
    eligible: impl Fn(&FontFace) -> bool,
    options: &FontOptions,
    covers: impl Fn(usize) -> bool,
    mut system: impl FnMut(&str) -> Option<T>,
    fallback: impl FnOnce() -> Option<T>,
) -> Option<ResolvedFace<T>> {
    let mut replacement = None;
    for family in families {
        let family = family.as_ref();
        if let Some(index) = find_matching_face(family, weight, style, options, |index, face| {
            eligible(face) && covers(index)
        }) {
            return Some(ResolvedFace::Configured(index));
        }
        if let Some(face) = system(family) {
            return Some(ResolvedFace::System(face));
        }
        replacement = replacement.or_else(|| {
            find_matching_face(family, weight, style, options, |_, face| eligible(face))
        });
    }
    fallback()
        .map(ResolvedFace::System)
        .or_else(|| replacement.map(ResolvedFace::Replacement))
}

#[cfg(test)]
mod tests;
