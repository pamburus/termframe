use std::borrow::Cow;

use svgkit::{Node, node::element};

use crate::{
    config::types::Number,
    render::{DrawingOptions, Padding},
};

/// Returns the document with its ids given a prefix unique to it, so that documents placed in the
/// same page, such as dark and light variants, do not refer to each other's elements.
pub(crate) fn resolve_ids(doc: &str) -> String {
    debug_assert!(
        doc.chars()
            .all(|c| is_xml_char(c) || ID_PREFIX.starts_with(c)),
        "text written without dropping the characters XML does not allow"
    );
    let prefix = format!("tf{:08x}-", fnv1a(doc.as_bytes()) as u32);
    debug_assert_eq!(prefix.len(), RESOLVED_PREFIX_LEN);
    doc.replace(ID_PREFIX, &prefix)
}

/// Length of the prefix that [`resolve_ids`] gives the ids.
const RESOLVED_PREFIX_LEN: usize = "tf00000000-".len();

/// Returns the length the text will have once [`resolve_ids`] has given its ids their prefix.
pub fn resolved_len(text: &str) -> usize {
    text.len() + text.matches(ID_PREFIX).count() * (RESOLVED_PREFIX_LEN - ID_PREFIX.len())
}

/// Placeholder for the prefix of element ids, replaced once the whole document is known.
///
/// It is a character XML does not allow, and [`xml_text`] drops such characters from every text
/// written into the document, so it appears nowhere else.
const ID_PREFIX: &str = "\u{1}";

/// Returns the id of an element with the given name.
pub(crate) fn id(name: &str) -> String {
    format!("{ID_PREFIX}{name}")
}

/// Returns a reference to the element with the given name.
pub(super) fn url(name: &str) -> String {
    format!("url(#{})", id(name))
}

/// Returns the 64-bit FNV-1a hash of the data, which stays the same across builds and platforms.
pub(super) fn fnv1a(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf29ce484222325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

/// Returns the text with each character XML 1.0 does not allow, which no escaping can represent,
/// replaced by `replacement`, borrowed if there is none.
///
/// Every text written into the document goes through it, so that the document stays well-formed.
pub(in crate::render) fn xml_text<'a>(
    text: &'a str,
    what: &str,
    replacement: &str,
) -> Cow<'a, str> {
    if text.chars().all(is_xml_char) {
        return Cow::Borrowed(text);
    }
    log::warn!("dropping characters XML does not allow from {what} {text:?}");
    let mut result = String::with_capacity(text.len());
    for c in text.chars() {
        match is_xml_char(c) {
            true => result.push(c),
            false => result.push_str(replacement),
        }
    }
    Cow::Owned(result)
}

/// Returns whether XML 1.0 allows the character in a document.
pub(super) fn is_xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | ' '..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
}

/// Creates a new SVG container element.
pub(super) fn container() -> element::SVG {
    let mut container = element::SVG::new();
    container.unassign("xmlns");
    container
}

/// Returns the opacity of the default background, or `None` if it is fully opaque.
pub(crate) fn background_opacity(cfg: &DrawingOptions) -> Option<f32> {
    let opacity = cfg.background_opacity.f32();
    (opacity < 1.0).then(|| opacity.max(0.0).r2p(cfg.precision))
}

/// Rounds a value to the specified precision.
///
/// # Arguments
///
/// * `value` - The value to round.
/// * `precision` - The number of decimal places to round to.
///
/// # Returns
///
/// The rounded value.
pub(super) fn r2p<T: RoundToPrecision>(value: T, precision: u8) -> T::Output {
    value.r2p(precision)
}

// ---

/// A trait for rounding values to a specified precision.
pub(super) trait RoundToPrecision {
    type Output;

    /// Rounds the value to the specified precision.
    ///
    /// # Arguments
    ///
    /// * `precision` - The number of decimal places to round to.
    ///
    /// # Returns
    ///
    /// The rounded value.
    fn r2p(&self, precision: u8) -> Self::Output;
}

impl RoundToPrecision for f32 {
    type Output = Self;

    fn r2p(&self, precision: u8) -> Self {
        let k = 10.0f32.powf(precision as f32);
        (self * k).round() / k
    }
}

impl RoundToPrecision for Number {
    type Output = f32;

    fn r2p(&self, precision: u8) -> Self::Output {
        r2p(<f32>::from(*self), precision)
    }
}

impl RoundToPrecision for (f32, f32) {
    type Output = Self;

    fn r2p(&self, precision: u8) -> Self {
        (r2p(self.0, precision), r2p(self.1, precision))
    }
}

impl RoundToPrecision for (f32, f32, f32, f32) {
    type Output = Self;

    fn r2p(&self, precision: u8) -> Self {
        (
            r2p(self.0, precision),
            r2p(self.1, precision),
            r2p(self.2, precision),
            r2p(self.3, precision),
        )
    }
}

impl RoundToPrecision for Padding {
    type Output = Self;

    fn r2p(&self, precision: u8) -> Self {
        Padding {
            left: self.left.r2p(precision).into(),
            right: self.right.r2p(precision).into(),
            top: self.top.r2p(precision).into(),
            bottom: self.bottom.r2p(precision).into(),
        }
    }
}

#[cfg(test)]
mod tests;
