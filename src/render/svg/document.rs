use svgkit::node::element;
use termwiz::surface::Surface;

use super::{Result, SvgRenderer, font::collect_font_faces, warn_unresolved};
use crate::render::artwork::{StillArtwork, resources::resolve_ids};

impl SvgRenderer {
    /// Composes a standalone SVG and writes it to the supplied destination.
    ///
    /// Propagates composition and write errors. The caller flushes the writer.
    pub fn render(&self, surface: &Surface, target: &mut dyn std::io::Write) -> Result<()> {
        Ok(target.write_all(self.render_document(surface)?.as_bytes())?)
    }

    /// Builds a complete SVG document with its final IDs.
    pub fn render_document(&self, surface: &Surface) -> Result<String> {
        self.serialize(self.composer.still(surface, self.bg(), self.fg())?)
    }

    pub(super) fn serialize(&self, artwork: StillArtwork) -> Result<String> {
        let StillArtwork {
            document,
            palette,
            font_faces,
            unresolved,
            ..
        } = artwork;
        warn_unresolved(unresolved);
        let mut palette_rules = super::palette::stylesheet(None, palette)?;
        let faces = collect_font_faces(&self.composer.options.font, font_faces)?;
        if !faces.is_empty() {
            if !palette_rules.is_empty() {
                palette_rules += "\n";
            }
            palette_rules += &faces.join("\n");
        }
        Ok(resolve_ids(
            &document.add(element::Style::new(palette_rules)).to_string(),
        ))
    }
}
