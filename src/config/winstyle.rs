// std imports
use std::{
    io,
    path::PathBuf,
    sync::{Arc, LazyLock},
};

// third-party imports
use rust_embed::RustEmbed;
use serde::Deserialize;
use thiserror::Error;

// local imports
use super::{
    CssColor, GradientStops,
    load::{self, Categorize, ErrorCategory, Load},
    types::{NonNegativeNumber, Number, PositiveNumber},
};
use crate::xerr::{HighlightQuoted, Suggestions};

// ---

// re-exports
pub use super::{PaddingOption, Selective, types::Percentage};

// ---

/// Error is an error which may occur in the application.
#[derive(Error, Debug)]
pub enum Error {
    /// Error when the window style is not found.
    #[error("unknown window style {}", .name.hlq())]
    WindowStyleNotFound {
        name: Arc<str>,
        suggestions: Suggestions,
    },

    /// Error when the window style file is not found.
    #[error("window style file {} not found", .path.hlq())]
    WindowStyleFileNotFound { path: PathBuf },

    /// Error when the window style file path is invalid.
    #[error("invalid window style file path {}", .path.hlq())]
    InvalidWindowStyleFilePath { path: PathBuf },

    /// Error when failing to list window styles.
    #[error("failed to list window styles: {source}")]
    FailedToListWindowStyles { source: io::Error },

    /// Error when failing to load a window style.
    #[error("failed to load window style {name}: {source}", name=.name.hlq())]
    Io { name: Arc<str>, source: io::Error },

    /// Error when failing to parse a window style.
    #[error("failed to parse window style {name}: {source}", name=.name.hlq())]
    FailedToParseWindowStyle {
        name: Arc<str>,
        source: load::ParseError,
    },
}

impl From<load::Error> for Error {
    fn from(err: load::Error) -> Self {
        match err {
            load::Error::ItemNotFound {
                name, suggestions, ..
            } => Self::WindowStyleNotFound { name, suggestions },
            load::Error::FileNotFound { path } => Self::WindowStyleFileNotFound { path },
            load::Error::InvalidFilePath { path } => Self::InvalidWindowStyleFilePath { path },
            load::Error::FailedToListItems { source, .. } => {
                Self::FailedToListWindowStyles { source }
            }
            load::Error::Io { name, source, .. } => Self::Io { name, source },
            load::Error::Parse { name, source, .. } => {
                Self::FailedToParseWindowStyle { name, source }
            }
        }
    }
}

impl Categorize for Error {
    fn category(&self) -> ErrorCategory {
        match self {
            Self::WindowStyleNotFound { .. } => ErrorCategory::ItemNotFound,
            _ => ErrorCategory::Other,
        }
    }
}

// ---

/// Configuration for window styles.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct WindowStyleConfig {
    pub window: Window,
}

impl Default for WindowStyleConfig {
    fn default() -> Self {
        DEFAULT.as_ref().clone()
    }
}

impl Default for &WindowStyleConfig {
    fn default() -> Self {
        &DEFAULT
    }
}

impl Load for WindowStyleConfig {
    type Assets = Assets;
    type Error = Error;

    fn category() -> &'static str {
        "window styles"
    }

    fn dir_name() -> &'static str {
        "window-styles"
    }

    fn is_not_found_error(err: &Error) -> bool {
        matches!(err, Error::WindowStyleNotFound { .. })
    }
}

/// Configuration for a window.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct Window {
    #[serde(default)]
    pub margin: PaddingOption,
    pub border: WindowBorder,
    pub header: WindowHeader,
    pub title: WindowTitle,
    pub buttons: WindowButtons,
    pub shadow: WindowShadow,
}

/// Configuration for a window border.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct WindowBorder {
    pub colors: WindowBorderColors,
    pub width: Number,
    pub radius: Number,
    pub gap: Option<Number>,
}

/// Colors for a window border.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct WindowBorderColors {
    pub outer: SelectiveColor,
    pub inner: SelectiveColor,
}

/// Configuration for a window header.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct WindowHeader {
    pub color: SelectiveColor,
    pub height: Number,
    pub border: Option<WindowHeaderBorder>,
}

/// Configuration for a window header border.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct WindowHeaderBorder {
    /// Draw the border inside the header instead of centering it on the bottom edge.
    #[serde(default)]
    pub inset: bool,
    pub color: SelectiveColor,
    pub width: Number,
}

/// Configuration for a window title.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct WindowTitle {
    pub color: SelectiveColor,
    pub font: Font,
}

/// Configuration for a font.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct Font {
    pub family: Vec<String>,
    pub size: Number,
    pub weight: Option<String>,
}

/// Configuration for window buttons.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct WindowButtons {
    pub position: WindowButtonsPosition,
    pub shape: Option<WindowButtonShape>,
    pub size: Number,
    pub roundness: Option<Number>,
    pub items: Vec<WindowButton>,
}

/// Configuration for a window button.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct WindowButton {
    pub offset: Number,
    pub fill: Option<SelectiveColor>,
    pub stroke: Option<SelectiveColor>,
    pub stroke_width: Option<Number>,
    /// Ellipses drawn in order over the button fill. Use an array even for one
    /// ellipse, or provide separate arrays for light and dark modes.
    pub overlay: Option<Selective<Vec<EllipseOverlay>>>,
    pub shadow: Option<WindowButtonShadow>,
    pub icon: Option<WindowButtonIcon>,
}

/// Shadow of a window button: a blurred copy of its shape under it.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct WindowButtonShadow {
    pub color: SelectiveColor,
    #[serde(default)]
    pub x: Number,
    #[serde(default)]
    pub y: Number,
    #[serde(default)]
    pub blur: Number,
    /// How much larger than the button the shadow is, or smaller when negative.
    #[serde(default)]
    pub spread: Number,
}

/// Position of window buttons.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WindowButtonsPosition {
    Left,
    Right,
}

/// Shape of a window button.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WindowButtonShape {
    Circle,
    Square,
}

/// Icon for a window button.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct WindowButtonIcon {
    pub kind: WindowButtonIconKind,
    pub size: Number,
    pub stroke: SelectiveColor,
    pub stroke_width: Option<Number>,
    pub stroke_linecap: Option<LineCap>,
    pub roundness: Option<Number>,
}

/// Kind of window button icon.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WindowButtonIconKind {
    Close,
    Minimize,
    Maximize,
}

/// Line cap style for a window button icon.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum LineCap {
    Round,
    Square,
    Butt,
}

/// Configuration for a window shadow.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct WindowShadow {
    pub enabled: bool,
    pub color: SelectiveColor,
    pub x: Number,
    pub y: Number,
    pub blur: Number,
}

/// Color that can be either uniform or adaptive based on the mode.
pub type SelectiveColor = Selective<CssColor>;

/// Ellipse optionally blurred and clipped to the shape it is drawn over.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct EllipseOverlay {
    pub ellipse: Ellipse,
    pub color: CssColor,
    /// Radial gradient as [offset, opacity] percentage pairs, in nondecreasing offset order.
    /// Opacity multiplies the color's alpha. An empty list leaves the color uniform.
    #[serde(default)]
    pub radial_opacity: GradientStops,
    /// Width of the outline in points, or none for a filled ellipse.
    pub width: Option<PositiveNumber>,
    /// Standard deviation of the blur in points.
    #[serde(default)]
    pub blur: NonNegativeNumber,
}

/// Ellipse in points, with its center relative to the center of the shape it is drawn over, and positive radii.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ellipse {
    #[serde(default)]
    pub cx: Number,
    #[serde(default)]
    pub cy: Number,
    pub rx: PositiveNumber,
    pub ry: PositiveNumber,
}

// ---

/// Embeds the assets for window styles.
#[derive(RustEmbed)]
#[folder = "assets/window-styles/"]
pub struct Assets;

static DEFAULT: LazyLock<Arc<WindowStyleConfig>> =
    LazyLock::new(|| Arc::new(WindowStyleConfig::load("macos").unwrap()));

#[cfg(test)]
mod tests;
