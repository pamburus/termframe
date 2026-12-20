use svgkit::{Document, node::element};
use termwiz::surface::Surface;

use super::{
    Layers, Result, ScreenPainter, SvgRenderer, WindowLayers, font::collect_font_faces,
    resources::resolve_ids,
};
use crate::render::FontOptions;

impl Layers {
    /// Puts the layers together into a standalone document, inside the window if there is one.
    fn into_document(self, window: Option<WindowLayers>, font: &FontOptions) -> Result<Document> {
        let (document, size) = match window {
            Some(window) => {
                let screen = self.screen.into_svg(false, Some(window.terminal_top));
                let size = window.size;
                (Document::new().add(window.around(screen)), size)
            }
            None => {
                let size = self.screen.size();
                (self.screen.into_svg(true, None), size)
            }
        };
        let mut style = self.style;
        let faces = collect_font_faces(font, self.font_faces)?;
        if !faces.is_empty() {
            if !style.is_empty() {
                style += "\n";
            }
            style += &faces.join("\n");
        }
        Ok(document
            .add(element::Style::new(style))
            .set("width", size.0)
            .set("height", size.1))
    }
}

impl SvgRenderer {
    /// Composes a standalone SVG and writes it to the supplied destination.
    ///
    /// Propagates composition and write errors. The caller flushes the writer.
    pub fn render(&self, surface: &Surface, target: &mut dyn std::io::Write) -> Result<()> {
        Ok(target.write_all(self.render_document(surface)?.as_bytes())?)
    }

    /// Builds a complete SVG document with its final IDs.
    pub fn render_document(&self, surface: &Surface) -> Result<String> {
        self.bind_surface(surface).render_document()
    }
}

impl ScreenPainter<'_> {
    pub(super) fn render_document(&self) -> Result<String> {
        let layers = self.render_layers(None, None)?;
        let window = self.render_window(layers.screen.size(), "");
        let doc = layers
            .into_document(window, &self.renderer.options.font)?
            .to_string();
        Ok(resolve_ids(&doc))
    }
}
