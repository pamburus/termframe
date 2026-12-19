use csscolorparser::Color;
use termwiz::surface::Surface;

use super::{Padding, PaintOptions, Render};
use crate::{Convert, term::ScreenRef};

pub use super::{Options, Result};
pub use resources::resolved_len;
pub use screen::{Layers, Screen, SharedDefinitions};
pub use window::WindowLayers;

pub mod animation;
mod document;
mod font;
mod resources;
mod screen;
mod window;

use resources::RoundToPrecision;
use window::make_window;

/// A renderer for generating SVG representations of terminal surfaces.
pub struct SvgRenderer {
    options: PaintOptions,
    window_margin: Padding,
    background: Option<Color>,
    foreground: Option<Color>,
}

impl From<PaintOptions> for SvgRenderer {
    /// Creates a painter from stable drawing inputs.
    fn from(options: PaintOptions) -> Self {
        let window_margin = options
            .drawing
            .window
            .margin
            .unwrap_or(options.window.margin)
            .resolve()
            .r2p(options.drawing.precision);
        Self {
            window_margin,
            options,
            background: None,
            foreground: None,
        }
    }
}

impl SvgRenderer {
    /// Creates a new `SvgRenderer` with the given options.
    pub fn new(options: Options) -> Self {
        let background = options.background;
        let foreground = options.foreground;
        Self {
            background,
            foreground,
            ..Self::from(PaintOptions::from(options))
        }
    }

    fn bg(&self) -> &Color {
        self.background.as_ref().unwrap_or(&self.options.theme.bg)
    }

    fn fg(&self) -> &Color {
        self.foreground.as_ref().unwrap_or(&self.options.theme.fg)
    }

    /// Renders a screen with its effective colors.
    pub fn render_screen(mut self, screen: ScreenRef<'_>) -> Result<String> {
        self.apply_screen_colors(screen);
        self.render_document(screen.surface)
    }

    fn apply_screen_colors(&mut self, screen: ScreenRef<'_>) {
        self.background = Some(screen.background.convert());
        self.foreground = Some(screen.foreground.convert());
    }

    ///
    /// Renders the window around a screen of the given size, if the window is enabled.
    /// The ids of its definitions start with `ids`, which keeps them apart from the
    /// definitions of other windows in the same document.
    pub fn render_window(&self, screen: (f32, f32), ids: &str) -> Option<WindowLayers> {
        let opt = &self.options;
        opt.drawing
            .window
            .enabled
            .then(|| make_window(opt, self.bg(), self.window_margin, screen, ids))
    }

    /// Paints a terminal surface into layers for still or animated composition.
    ///
    /// The layers can be reused across frames before the document is serialized.
    ///
    /// The palette rules apply within a container of the given `class`, if any.
    /// The text rows are given to `shared`, if any, to be defined once and referenced.
    pub fn render_layers(
        &self,
        surface: &Surface,
        class: Option<&str>,
        shared: Option<&mut dyn SharedDefinitions>,
    ) -> Result<Layers> {
        screen::paint(&self.options, self.bg(), self.fg(), surface, class, shared)
    }
}

impl Render for SvgRenderer {
    fn render(&self, surface: &Surface, target: &mut dyn std::io::Write) -> Result<()> {
        Self::render(self, surface, target)
    }
}

#[cfg(test)]
mod tests;
