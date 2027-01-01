use std::ops::RangeInclusive;

use schemars::JsonSchema;
use serde::Deserialize;

/// A font path or URL, optionally restricted to CSS Unicode ranges.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(
    untagged,
    expecting = "a font path or URL, or a table with source and unicode-range (e.g. U+41, U+400-4FF)",
    deny_unknown_fields,
    rename_all_fields = "kebab-case"
)]
pub enum FontSource {
    Location(String),
    Restricted {
        source: String,
        unicode_range: UnicodeRange,
    },
}

impl FontSource {
    pub(crate) fn parts(&self) -> (&str, Option<&UnicodeRange>) {
        match self {
            Self::Location(source) => (source, None),
            Self::Restricted {
                source,
                unicode_range,
            } => (source, Some(unicode_range)),
        }
    }
}

/// Comma-separated Unicode code points or inclusive ranges, e.g. U+41, U+400-4FF.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String")]
pub struct UnicodeRange {
    css: String,
    intervals: Vec<RangeInclusive<u32>>,
}

impl UnicodeRange {
    pub(crate) fn contains(&self, ch: char) -> bool {
        self.intervals
            .iter()
            .any(|range| range.contains(&(ch as u32)))
    }

    pub(crate) fn css(&self) -> &str {
        &self.css
    }
}

impl TryFrom<String> for UnicodeRange {
    type Error = &'static str;

    fn try_from(css: String) -> Result<Self, Self::Error> {
        fn point(value: &str) -> Option<u32> {
            (value.len() <= 6 && value.bytes().all(|b| b.is_ascii_hexdigit()))
                .then(|| u32::from_str_radix(value, 16).ok())
                .flatten()
        }
        let mut intervals = Vec::new();
        for item in css.split(',') {
            let item = item.trim_matches([' ', '\t', '\r', '\n']);
            let value = item
                .strip_prefix("U+")
                .or_else(|| item.strip_prefix("u+"))
                .ok_or("expected U+")?;
            let (first, last) = value.split_once('-').unwrap_or((value, value));
            let first = point(first).ok_or("invalid start")?;
            let last = point(last).ok_or("invalid end")?;
            if first > last || last > 0x10ffff {
                return Err("invalid Unicode range");
            }
            intervals.push(first..=last);
        }
        Ok(Self { css, intervals })
    }
}

#[cfg(test)]
mod tests;
