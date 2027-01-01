//! Shared terminal and window composition in SVG drawing primitives.

use csscolorparser::Color;
use indexmap::IndexSet;
use svgkit::{Document, Node};
use termwiz::surface::Surface;

use super::{FontStyle, FontWeight, Padding, PaintOptions, Result};
use crate::{
    Convert,
    font::{FontMatcher, find_matching_font_in},
    term::ScreenRef,
};

pub(super) mod font;
pub(super) mod resources;
pub(super) mod screen;
pub(super) mod window;

pub use screen::{Layers, Screen, SharedDefinitions};
pub use window::WindowLayers;

pub(crate) fn fit_window_title(
    drawing: &super::DrawingOptions,
    window: &super::Window,
    columns: usize,
    size: f32,
    advance: f32,
    title: &str,
) -> String {
    let fp = drawing.precision;
    let padding = (drawing.padding * size).r2p(fp);
    let (_, width) = screen::screen_width(columns, advance, size, fp, padding);
    window::fit_title(window, width, size, advance, fp, title)
}

use resources::RoundToPrecision;

pub(super) struct Composer {
    pub(super) options: PaintOptions,
    window_margin: Padding,
    match_font: FontMatcher,
}

impl Composer {
    pub(super) fn new(options: PaintOptions, match_font: FontMatcher) -> Self {
        let window_margin = options
            .drawing
            .window
            .margin
            .unwrap_or(options.window.margin)
            .resolve()
            .r2p(options.drawing.precision);
        Self {
            options,
            window_margin,
            match_font,
        }
    }

    pub(super) fn layers(
        &self,
        surface: &Surface,
        background: &Color,
        foreground: &Color,
        shared: Option<&mut dyn SharedDefinitions>,
    ) -> Result<(Layers, IndexSet<char>)> {
        screen::paint(
            &self.options,
            background,
            foreground,
            surface,
            shared,
            self.match_font,
        )
    }

    pub(super) fn window(
        &self,
        background: &Color,
        screen: (f32, f32),
        ids: &str,
    ) -> Option<WindowLayers> {
        self.options.drawing.window.enabled.then(|| {
            window::make_window(&self.options, background, self.window_margin, screen, ids)
        })
    }

    fn title_font_faces<'a>(&'a self, title: &'a str) -> impl Iterator<Item = usize> + 'a {
        let config = &self.options.window.title.font;
        let weight = match config.weight.as_deref() {
            Some("bold" | "bolder") => FontWeight::Bold,
            Some("lighter") => FontWeight::Fixed(100),
            Some(value) => value.parse().map_or(FontWeight::Normal, FontWeight::Fixed),
            None => FontWeight::Normal,
        };
        title.chars().filter_map(move |ch| {
            find_matching_font_in(
                ch,
                weight,
                FontStyle::Normal,
                &self.options.font,
                &config.family,
            )
        })
    }

    pub(super) fn screen(&self, screen: ScreenRef<'_>) -> Result<StillArtwork> {
        self.still(
            screen.surface,
            &screen.background.convert(),
            &screen.foreground.convert(),
        )
    }

    pub(super) fn still(
        &self,
        surface: &Surface,
        background: &Color,
        foreground: &Color,
    ) -> Result<StillArtwork> {
        let (layers, unresolved) = self.layers(surface, background, foreground, None)?;
        let mut font_faces = layers.font_faces;
        let (document, size, terminal_index) =
            match self.window(background, layers.screen.size(), "") {
                Some(window) => {
                    if let Some(title) = &window.visible_title {
                        font_faces.extend(self.title_font_faces(title));
                    }
                    let screen = layers.screen.into_svg(false, Some(window.terminal_top));
                    let (group, index) = window.around(screen);
                    (Document::new().add(group), window.size, Some(index))
                }
                None => {
                    let size = layers.screen.size();
                    (layers.screen.into_svg(true, None), size, None)
                }
            };
        Ok(StillArtwork {
            document: document.set("width", size.0).set("height", size.1),
            size,
            terminal_index,
            palette: layers.palette,
            font_faces,
            unresolved,
        })
    }
}

/// Shared still scene. Keep geometry, text, and paint explicit in the tree.
/// Definitions may supply local clips, masks, and blur filters. Stylesheets
/// and reusable element references belong to SVG serialization.
pub(super) struct StillArtwork {
    pub(super) document: Document,
    pub(super) size: (f32, f32),
    terminal_index: Option<usize>,
    pub(super) palette: Vec<(String, String)>,
    pub(super) font_faces: std::collections::HashSet<usize>,
    pub(super) unresolved: IndexSet<char>,
}

impl StillArtwork {
    pub(super) fn terminal(&self) -> &dyn Node {
        match self.terminal_index {
            Some(index) => self.document.get_children().unwrap()[0]
                .get_children()
                .unwrap()[index]
                .as_ref(),
            None => &self.document,
        }
    }
}
