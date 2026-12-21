use csscolorparser::Color;
use termwiz::surface::Surface;

use super::{PaintOptions, Render, artwork::Composer};
use crate::term::ScreenRef;

pub use super::{
    Options, Result,
    artwork::{Screen, SharedDefinitions, WindowLayers, resources::resolved_len},
};

pub mod animation;
mod document;
mod font;
mod palette;

/// The parts of an SVG terminal screen.
pub struct Layers {
    pub screen: Screen,
    pub style: String,
    pub font_faces: std::collections::HashSet<usize>,
}

/// A renderer for generating SVG representations of terminal surfaces.
pub struct SvgRenderer {
    composer: Composer,
    background: Option<Color>,
    foreground: Option<Color>,
}

impl From<PaintOptions> for SvgRenderer {
    fn from(options: PaintOptions) -> Self {
        Self {
            composer: Composer::new(options, crate::font::find_matching_font),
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
        self.background
            .as_ref()
            .unwrap_or(&self.composer.options.theme.bg)
    }

    fn fg(&self) -> &Color {
        self.foreground
            .as_ref()
            .unwrap_or(&self.composer.options.theme.fg)
    }

    /// Renders a screen with its effective colors.
    pub fn render_screen(&self, screen: ScreenRef<'_>) -> Result<String> {
        self.serialize(self.composer.screen(screen)?)
    }

    /// Renders the window around a screen of the given size, if the window is enabled.
    /// The ids of its definitions start with `ids`, which keeps them apart from the
    /// definitions of other windows in the same document.
    pub fn render_window(&self, screen: (f32, f32), ids: &str) -> Option<WindowLayers> {
        self.composer.window(self.bg(), screen, ids)
    }

    /// Paints a terminal surface into layers for still or animated composition.
    ///
    /// The layers can be reused across frames before the document is serialized.
    /// The palette rules apply within a container of the given `class`, if any.
    /// The text rows are given to `shared`, if any, to be defined once and referenced.
    pub fn render_layers(
        &self,
        surface: &Surface,
        class: Option<&str>,
        shared: Option<&mut dyn SharedDefinitions>,
    ) -> Result<Layers> {
        let (layers, unresolved) = self
            .composer
            .layers(surface, self.bg(), self.fg(), shared)?;
        warn_unresolved(unresolved);
        Ok(Layers {
            style: palette::stylesheet(class, layers.palette)?,
            screen: layers.screen,
            font_faces: layers.font_faces,
        })
    }
}

fn warn_unresolved(chars: indexmap::IndexSet<char>) {
    for ch in chars {
        log::warn!("font not found for character {ch:2} ({ch:?})");
    }
}

impl Render for SvgRenderer {
    fn render(&self, surface: &Surface, target: &mut dyn std::io::Write) -> Result<()> {
        Self::render(self, surface, target)
    }
}

#[cfg(test)]
mod tests;
