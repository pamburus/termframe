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
use std::{io, rc::Rc};

// third-party imports
use csscolorparser::Color;
use termwiz::surface::Surface;

// local imports
use crate::{
    config::{
        Padding, PaddingOption, Settings, VarPalette, mode::Mode, types::Number, winstyle::Window,
    },
    theme::Theme,
};

// modules
mod artwork;
pub(crate) use artwork::fit_window_title;
mod glyphs;
pub mod png;
pub mod svg;
mod tracing;

// re-exports
pub use crate::font::{
    CharSet, CharSetFn, FontFace, FontMetrics, FontOptions, FontStyle, FontWeight, FontWeights,
};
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

/// Stable inputs to terminal and window composition.
#[derive(Debug, Clone)]
pub struct PaintOptions {
    pub drawing: DrawingOptions,
    pub font: FontOptions,
    pub theme: Rc<Theme>,
    pub window: Window,
    pub title: Option<String>,
    pub mode: Mode,
}

/// Layout and drawing choices shared by still and animated output.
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
    pub trim_font_families: bool,
    pub var_palette: VarPalette,
    pub window: WindowOptions,
}

/// Window drawing options used with the resolved window style.
#[derive(Debug, Clone)]
pub struct WindowOptions {
    pub enabled: bool,
    pub shadow: bool,
    pub margin: Option<PaddingOption>,
}

impl DrawingOptions {
    fn uses_palette_variables(&self) -> bool {
        self.var_palette != VarPalette::Off
    }

    fn uses_inline_palette(&self) -> bool {
        self.var_palette == VarPalette::Inline
    }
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
            trim_font_families: settings.rendering.svg.trim_font_families,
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

#[cfg(test)]
mod tests;
