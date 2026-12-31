//! In-process rasterization of termframe's still artwork.

mod paint;
mod path;
mod text;

use anyhow::{Context, ensure};
use tiny_skia::Pixmap;

use super::{PaintOptions, artwork::Composer};
use crate::{config::VarPalette, term::ScreenRef};

const LAYOUT_PRECISION: u8 = 3;
// Artwork units for cell backgrounds and built-in glyphs.
const ARTWORK_STROKE: f32 = 0.025;
const MAX_PIXELS: f64 = 64_000_000.0;

/// Scale and density settings for still PNG rendering.
pub struct Options {
    scale: f32,
    pixels_per_meter: u32,
}

impl Options {
    /// Validates PNG settings before terminal capture begins.
    pub fn new(scale: f32, dpi: f32) -> anyhow::Result<Self> {
        ensure!(
            scale.is_finite() && scale > 0.0,
            "PNG scale must be positive and finite"
        );
        let dpi = f64::from(dpi) * f64::from(scale);
        let pixels_per_meter = (dpi / 0.0254).round().max(1.0);
        ensure!(
            dpi.is_finite() && dpi > 0.0 && pixels_per_meter <= f64::from(u32::MAX),
            "PNG DPI is outside the supported range"
        );
        Ok(Self {
            scale,
            pixels_per_meter: pixels_per_meter as u32,
        })
    }

    /// Rasterizes the same still artwork used by the SVG renderer.
    pub(crate) fn render(
        &self,
        mut options: PaintOptions,
        data: Vec<Vec<u8>>,
        screen: ScreenRef<'_>,
    ) -> anyhow::Result<Vec<u8>> {
        options.drawing.var_palette = VarPalette::Off;
        options.drawing.precision = LAYOUT_PRECISION;
        options.drawing.stroke = Some(ARTWORK_STROKE.into());
        let composer = Composer::new(options, crate::font::find_matching_font);
        let artwork = composer.screen(screen)?;
        let (width, height) = self.dimensions(artwork.size)?;
        let mut pixmap = Pixmap::new(width, height).context("could not allocate PNG bitmap")?;
        paint::draw(
            &mut pixmap,
            &artwork.document,
            artwork.terminal(),
            artwork.size,
            self.scale,
            text::Fonts::new(&composer.options.font, data)?,
            &composer.options.window.title.font.family,
        )
        .and_then(|()| self.encode(pixmap))
    }

    fn dimensions(&self, (width, height): (f32, f32)) -> anyhow::Result<(u32, u32)> {
        let scale = f64::from(self.scale);
        let width = (f64::from(width) * scale).ceil();
        let height = (f64::from(height) * scale).ceil();
        ensure!(
            width > 0.0 && height > 0.0 && width * height <= MAX_PIXELS,
            "scaled PNG dimensions exceed the supported pixel area"
        );
        Ok((width as u32, height as u32))
    }

    fn encode(&self, pixmap: Pixmap) -> anyhow::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, pixmap.width(), pixmap.height());
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        encoder.set_pixel_dims(Some(png::PixelDimensions {
            xppu: self.pixels_per_meter,
            yppu: self.pixels_per_meter,
            unit: png::Unit::Meter,
        }));
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&pixmap.take_demultiplied())?;
        writer.finish()?;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests;
