// std imports
use std::{
    collections::BTreeMap,
    io,
    path::PathBuf,
    sync::{Arc, LazyLock},
};

// third-party imports
use csscolorparser::Color;
use rust_embed::RustEmbed;
use serde::{Deserialize, Deserializer, de::IgnoredAny};
use thiserror::Error;

// local imports
use super::{
    load::{self, Categorize, ErrorCategory, Load},
    mode::Mode,
    types::Number,
};
use crate::xerr::{HighlightQuoted, Suggestions};

// ---

// re-exports
pub use super::PaddingOption;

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
    #[schemars(with = "Selective<super::schema::CssColor>")]
    pub outer: SelectiveColor,
    #[schemars(with = "Selective<super::schema::CssColor>")]
    pub inner: SelectiveColor,
}

/// Configuration for a window header.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct WindowHeader {
    #[schemars(with = "Selective<super::schema::CssColor>")]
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
    #[schemars(with = "Selective<super::schema::CssColor>")]
    pub color: SelectiveColor,
    pub width: Number,
}

/// Configuration for a window title.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct WindowTitle {
    #[schemars(with = "Selective<super::schema::CssColor>")]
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
    #[schemars(with = "Option<Selective<super::schema::CssColor>>")]
    pub fill: Option<SelectiveColor>,
    #[schemars(with = "Option<Selective<super::schema::CssColor>>")]
    pub stroke: Option<SelectiveColor>,
    pub stroke_width: Option<Number>,
    /// Blurred ellipses drawn in order over the fill within the button's shape, for shading,
    /// the same in both modes or separate ones for the dark and the light mode.
    #[serde(default, deserialize_with = "deserialize_overlay")]
    pub overlay: Option<Selective<Layers<BlurredEllipse>>>,
    pub shadow: Option<WindowButtonShadow>,
    pub icon: Option<WindowButtonIcon>,
}

// Serde discards errors from untagged variants. Keep each layer's result
// until we know the mode and layer number to include in the diagnostic.
struct OverlayLayer(Result<BlurredEllipse, String>);

impl<'de> Deserialize<'de> for OverlayLayer {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self(
            BlurredEllipse::deserialize(deserializer).map_err(|error| error.to_string()),
        ))
    }
}

fn deserialize_overlay<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Selective<Layers<BlurredEllipse>>>, D::Error> {
    let overlay = Option::<Selective<Layers<OverlayLayer>>>::deserialize(deserializer)?;
    let validate = |Layers(layers): Layers<OverlayLayer>, name: &str| {
        let mut validated = Vec::with_capacity(layers.len());
        for (index, layer) in layers.into_iter().enumerate() {
            let number = index + 1;
            let layer = layer.0.map_err(|error| {
                <D::Error as serde::de::Error>::custom(format!("{name} layer {number}: {error}"))
            })?;
            if let Some(width) = layer.width
                && width.f32() <= 0.0
            {
                return Err(serde::de::Error::custom(format!(
                    "{name} layer {number} width must be positive, got {width}"
                )));
            }
            let blur = layer.blur.f32();
            if blur < 0.0 {
                return Err(serde::de::Error::custom(format!(
                    "{name} layer {number} blur must be non-negative, got {blur}"
                )));
            }
            for (i, pair) in layer.radial_opacity.windows(2).enumerate() {
                if pair[1][0].get() < pair[0][0].get() {
                    return Err(serde::de::Error::custom(format!(
                        "{name} layer {number} radial-opacity pair {} decreases from {}% to {}%",
                        i + 2,
                        pair[0][0].get(),
                        pair[1][0].get()
                    )));
                }
            }
            validated.push(layer);
        }
        Ok::<_, D::Error>(Layers(validated))
    };
    overlay
        .map(|value| match value {
            Selective::Uniform(layers) => validate(layers, "overlay").map(Selective::Uniform),
            Selective::Adaptive { light, dark } => Ok(Selective::Adaptive {
                light: validate(light, "overlay.light")?,
                dark: validate(dark, "overlay.dark")?,
            }),
        })
        .transpose()
}

/// One item or a list of items drawn in order.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(from = "OneOrMany<T>")]
pub struct Layers<T>(pub Vec<T>);

impl<T> From<OneOrMany<T>> for Layers<T> {
    fn from(value: OneOrMany<T>) -> Self {
        match value {
            OneOrMany::One(item) => Self(vec![item]),
            OneOrMany::Many(items) => Self(items),
        }
    }
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
enum OneOrMany<T> {
    // OverlayLayer captures errors even for non-maps, so try lists first.
    Many(Vec<T>),
    One(T),
}

/// Shadow of a window button: a blurred copy of its shape under it.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(deny_unknown_fields)]
pub struct WindowButtonShadow {
    #[schemars(with = "Selective<super::schema::CssColor>")]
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
    #[schemars(with = "Selective<super::schema::CssColor>")]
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
    #[schemars(with = "Selective<super::schema::CssColor>")]
    pub color: SelectiveColor,
    pub x: Number,
    pub y: Number,
    pub blur: Number,
}

/// Value that can be either uniform or adaptive based on the mode.
#[derive(Debug, Clone, schemars::JsonSchema)]
#[schemars(untagged)]
pub enum Selective<T> {
    Uniform(T),
    #[schemars(extend("additionalProperties" = false))]
    Adaptive {
        light: T,
        dark: T,
    },
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Selective<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Untagged matching discards variant errors. Report extra keys after matching
        // so the diagnostic names the offending key.
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Value<T> {
            Adaptive {
                light: T,
                dark: T,
                #[serde(flatten)]
                extra: BTreeMap<String, IgnoredAny>,
            },
            // Overlay decoding retains layer errors, so try the mode map first.
            Uniform(T),
        }

        match Value::deserialize(deserializer)? {
            Value::Uniform(value) => Ok(Self::Uniform(value)),
            Value::Adaptive { light, dark, extra } => {
                if let Some(key) = extra.keys().next() {
                    return Err(serde::de::Error::unknown_field(key, &["light", "dark"]));
                }
                Ok(Self::Adaptive { light, dark })
            }
        }
    }
}

impl<T> Selective<T> {
    /// Resolves the value based on the mode.
    pub fn resolve(&self, mode: Mode) -> &T {
        match self {
            Self::Uniform(value) => value,
            Self::Adaptive { light, dark } => match mode {
                Mode::Light => light,
                Mode::Dark => dark,
            },
        }
    }
}

/// Color that can be either uniform or adaptive based on the mode.
pub type SelectiveColor = Selective<Color>;

/// Ellipse blurred and clipped to the shape it is drawn over.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct BlurredEllipse {
    pub ellipse: Ellipse,
    #[schemars(with = "super::schema::CssColor")]
    pub color: Color,
    /// Radial gradient as [offset, opacity] percentage pairs, in nondecreasing offset order.
    /// Opacity multiplies the color's alpha. An empty list leaves the color uniform.
    #[serde(default)]
    pub radial_opacity: Vec<[Percentage; 2]>,
    /// Width of the outline in points, or none for a filled ellipse.
    #[schemars(extend("exclusiveMinimum" = 0))]
    pub width: Option<Number>,
    /// Standard deviation of the blur in points.
    #[schemars(extend("minimum" = 0))]
    #[serde(default)]
    pub blur: Number,
}

/// A whole percentage from 0 to 100.
#[derive(Debug, Deserialize, Clone, Copy, schemars::JsonSchema)]
#[serde(try_from = "u8")]
#[schemars(extend("maximum" = 100))]
pub struct Percentage(u8);

impl Percentage {
    pub fn get(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Percentage {
    type Error = &'static str;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        if value > 100 {
            return Err("percentage exceeds 100");
        }
        Ok(Self(value))
    }
}

/// Ellipse in points, with its center relative to the center of the shape it is drawn over, and positive radii.
#[derive(Debug, Deserialize, Clone, schemars::JsonSchema)]
#[serde(try_from = "EllipseSpec")]
pub struct Ellipse {
    pub cx: Number,
    pub cy: Number,
    pub rx: Number,
    pub ry: Number,
}

/// Ellipse as written in a window style file.
#[derive(Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct EllipseSpec {
    #[serde(default)]
    cx: Number,
    #[serde(default)]
    cy: Number,
    #[schemars(extend("exclusiveMinimum" = MIN_ELLIPSE_RADIUS))]
    rx: Number,
    #[schemars(extend("exclusiveMinimum" = MIN_ELLIPSE_RADIUS))]
    ry: Number,
}

const MIN_ELLIPSE_RADIUS: f32 = 0.0;

impl TryFrom<EllipseSpec> for Ellipse {
    type Error = &'static str;

    fn try_from(spec: EllipseSpec) -> Result<Self, Self::Error> {
        if f32::from(spec.rx) <= MIN_ELLIPSE_RADIUS || f32::from(spec.ry) <= MIN_ELLIPSE_RADIUS {
            return Err("the radii of an ellipse must be positive");
        }
        let EllipseSpec { cx, cy, rx, ry } = spec;
        Ok(Self { cx, cy, rx, ry })
    }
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
