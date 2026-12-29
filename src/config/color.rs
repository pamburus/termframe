//! CSS colors shared by themes and window styles.

// third-party imports
use csscolorparser::Color;
use derive_more::{Deref, DerefMut};
use serde::Deserialize;

mod schema;

/// CSS color. The loader validates function arguments, including nested colors.
#[derive(Debug, Clone, Copy, PartialEq, Deref, DerefMut, Deserialize, schemars::JsonSchema)]
#[serde(transparent)]
#[schemars(with = "schema::Format")]
pub struct CssColor(Color);

impl From<Color> for CssColor {
    fn from(color: Color) -> Self {
        Self(color)
    }
}
