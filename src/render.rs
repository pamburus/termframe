//! Terminal screen painting and SVG document composition.
//!
//! [`SvgRenderer::render_layers`](svg::SvgRenderer::render_layers) paints a
//! terminal surface into reusable layers. For a still SVG, use
//! [`SvgRenderer::render_screen`](svg::SvgRenderer::render_screen) to compose
//! a screen with its effective colors. For animation, use
//! [`render_paint_playback`](svg::animation::render_paint_playback) to compose
//! captured screens and their playback timing into one document.
//! Both paths use the same painter. The application selects the destination
//! and writes and flushes the resulting document.

// std imports
use std::{collections::HashSet, io, rc::Rc};

// third-party imports
use csscolorparser::Color;
use termwiz::surface::Surface;

// local imports
use crate::{
    config::{Padding, PaddingOption, Settings, mode::Mode, types::Number, winstyle::Window},
    fontformat::FontFormat,
    theme::Theme,
};

// modules
mod glyphs;
pub mod svg;
mod tracing;

// re-exports
pub type Result<T> = anyhow::Result<T>;

/// Compatibility interface for writing a standalone SVG from a terminal surface.
///
/// For concrete SVG renderers, call [`SvgRenderer::render`](svg::SvgRenderer::render)
/// to write to an existing destination, or
/// [`SvgRenderer::render_document`](svg::SvgRenderer::render_document) to obtain
/// the document as a string. Existing trait bounds, trait objects, and fully
/// qualified calls can continue using this interface.
pub trait Render {
    /// Compose the surface as a standalone document and write it to the target.
    /// The caller owns and flushes the target.
    #[allow(dead_code)]
    fn render(&self, surface: &Surface, target: &mut dyn io::Write) -> Result<()>;
}

/// Legacy rendering options accepted at the SVG entry points.
#[derive(Debug, Clone)]
pub struct Options {
    pub settings: Rc<Settings>,
    pub font: FontOptions,
    pub theme: Rc<Theme>,
    pub window: Window,
    pub title: Option<String>,
    pub mode: Mode,
    pub background: Option<Color>,
    pub foreground: Option<Color>,
}

impl Options {
    /// Get the background color, falling back to the theme's background color if not set.
    pub fn bg(&self) -> &Color {
        self.background.as_ref().unwrap_or(&self.theme.bg)
    }

    /// Get the foreground color, falling back to the theme's foreground color if not set.
    pub fn fg(&self) -> &Color {
        self.foreground.as_ref().unwrap_or(&self.theme.fg)
    }
}

/// Stable inputs to the SVG painter.
#[derive(Debug, Clone)]
pub struct PaintOptions {
    pub drawing: DrawingOptions,
    pub font: FontOptions,
    pub theme: Rc<Theme>,
    pub window: Window,
    pub title: Option<String>,
    pub mode: Mode,
}

/// Layout and drawing choices shared by still and animated SVGs.
#[derive(Debug, Clone)]
pub struct DrawingOptions {
    pub padding: Padding,
    pub line_height: Number,
    pub faint_opacity: Number,
    pub background_opacity: Number,
    pub bold_is_bright: bool,
    pub builtin_glyphs: bool,
    pub stroke: Option<Number>,
    pub precision: u8,
    pub var_palette: bool,
    pub window: WindowOptions,
}

/// Window drawing options used with the resolved window style.
#[derive(Debug, Clone)]
pub struct WindowOptions {
    pub enabled: bool,
    pub shadow: bool,
    pub margin: Option<PaddingOption>,
}

impl From<&Settings> for DrawingOptions {
    fn from(settings: &Settings) -> Self {
        Self {
            padding: settings.padding.resolve(),
            line_height: settings.rendering.line_height,
            faint_opacity: settings.rendering.faint_opacity,
            background_opacity: settings.rendering.background_opacity,
            bold_is_bright: settings.rendering.bold_is_bright,
            builtin_glyphs: settings.rendering.builtin_glyphs,
            stroke: settings.rendering.svg.stroke,
            precision: settings.rendering.svg.precision,
            var_palette: settings.rendering.svg.var_palette,
            window: WindowOptions {
                enabled: settings.window.enabled,
                shadow: settings.window.shadow,
                margin: settings.window.margin,
            },
        }
    }
}

impl From<Options> for PaintOptions {
    fn from(options: Options) -> Self {
        Self {
            drawing: options.settings.as_ref().into(),
            font: options.font,
            theme: options.theme,
            window: options.window,
            title: options.title,
            mode: options.mode,
        }
    }
}

/// Options for configuring font properties.
#[derive(Debug, Clone)]
pub struct FontOptions {
    pub family: Vec<String>,
    pub size: f32,
    pub metrics: FontMetrics,
    pub faces: Vec<FontFace>,
    pub weights: FontWeights,
}

/// Metrics for font dimensions.
#[derive(Debug, Clone)]
pub struct FontMetrics {
    pub width: f32,
    pub ascender: f32,
    pub descender: f32,
}

/// Weights for different font styles.
#[derive(Debug, Clone)]
pub struct FontWeights {
    pub normal: FontWeight,
    pub bold: FontWeight,
    pub faint: FontWeight,
}

impl Default for FontWeights {
    fn default() -> Self {
        Self {
            normal: FontWeight::Normal,
            bold: FontWeight::Bold,
            faint: FontWeight::Normal,
        }
    }
}

/// Representation of a font face.
#[derive(Debug, Clone)]
pub struct FontFace {
    pub family: String,
    pub weight: FontWeight,
    pub style: Option<FontStyle>,
    pub url: String,
    pub format: Option<FontFormat>,
    pub chars: Rc<dyn CharSet>,
    pub metrics_match: bool,
}

/// Enum representing different font styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)]
pub enum FontStyle {
    Normal,
    Italic,
    Oblique,
}

/// Enum representing different font weights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)]
pub enum FontWeight {
    Normal,
    Bold,
    Fixed(u16),
    Variable(u16, u16),
}

impl FontWeight {
    /// Get the range of the font weight.
    pub fn range(&self) -> (u16, u16) {
        match self {
            Self::Normal => (400, 400),
            Self::Bold => (600, 600),
            Self::Fixed(weight) => (*weight, *weight),
            Self::Variable(min, max) => (*min, *max),
        }
    }
}

/// Trait for character sets.
pub trait CharSet: std::fmt::Debug {
    /// Check if the character set contains the given character.
    fn has_char(&self, ch: char) -> bool;
}

impl CharSet for HashSet<char> {
    fn has_char(&self, ch: char) -> bool {
        self.contains(&ch)
    }
}

/// Wrapper for a function that checks if a character is in a set.
pub struct CharSetFn<F>(F);

impl<F> std::fmt::Debug for CharSetFn<F>
where
    F: Fn(char) -> bool,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CharSetFn").finish()
    }
}

impl<F> CharSet for CharSetFn<F>
where
    F: Fn(char) -> bool,
{
    fn has_char(&self, ch: char) -> bool {
        self.0(ch)
    }
}

impl<F> CharSetFn<F> {
    /// Create a new CharSetFn from a function.
    pub fn new(f: F) -> Self {
        Self(f)
    }
}

#[cfg(test)]
mod tests;
