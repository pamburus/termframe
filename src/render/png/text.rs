//! Native shaping and glyph rasterization for still artwork text.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    ops::Range,
    rc::Rc,
    sync::Arc,
};

use anyhow::{Context, anyhow};
use harfrust::{Buffer, Direction, Font, Script, ShapeOptions, ShaperFont, Tag};
use indexmap::IndexMap;
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    attribute::{Attributes, Style as FaceStyle},
    bitmap::{BitmapData, BitmapGlyph, Origin},
    instance::{LocationRef, Size},
    outline::{DrawSettings, OutlineGlyphCollection, OutlinePen},
    raw::TableProvider,
};
use svgkit::Node;
use tiny_skia::{
    BlendMode, Color, ColorU8, FillRule, FilterQuality, IntRect, LineCap, LineJoin, Paint, Path,
    PathBuilder, Pixmap, PixmapPaint, PremultipliedColorU8, Rect, Stroke, StrokeDash, Transform,
};
use unicode_segmentation::UnicodeSegmentation;

use super::{
    paint::{Brush, Style, color, with_opacity},
    path::{attribute, length},
};
use crate::{
    font::{ResolvedFace, resolve_face, sfnt, system::SystemFonts},
    render::{FontOptions, FontStyle, FontWeight},
};

mod item;

pub(super) struct Fonts<'a> {
    options: &'a FontOptions,
    faces: Vec<Rc<Face>>,
    system: SystemFonts,
    unresolved: RefCell<HashSet<char>>,
    system_faces: RefCell<HashMap<fontdb::ID, Option<Rc<Face>>>>,
}

struct Face {
    bytes: Arc<Vec<u8>>,
    index: u32,
    font: Font,
}

impl<'a> Fonts<'a> {
    pub(super) fn new(options: &'a FontOptions, data: Vec<Vec<u8>>) -> anyhow::Result<Self> {
        let faces = options
            .faces
            .iter()
            .zip(data)
            .map(|(face, bytes)| {
                let bytes = sfnt(bytes)?;
                Face::new(bytes, 0)
                    .map(Rc::new)
                    .with_context(|| format!("unsupported raster font {}", face.family))
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        Ok(Self {
            options,
            faces,
            system: SystemFonts::default(),
            unresolved: RefCell::new(HashSet::new()),
            system_faces: RefCell::new(HashMap::new()),
        })
    }

    pub(super) fn draw(
        &self,
        pixmap: &mut Pixmap,
        node: &'a dyn Node,
        style: Style<'a>,
    ) -> anyhow::Result<()> {
        // Group by span for compositing, retaining visual cluster positions
        // even when bidi reordering visits the same span more than once.
        let mut groups = IndexMap::<usize, Vec<(usize, Run)>>::new();
        let mut advance = 0.0;
        let mut cluster_count = 0;
        let mut text = String::new();
        let mut spans = Vec::new();
        for child in node.get_children().into_iter().flatten() {
            let child = child.as_ref();
            let span_style = if child.get_attributes().is_none() {
                style
            } else {
                style.inherit(child)?
            };
            let content = if child.get_attributes().is_none() {
                text_node(child)
            } else {
                child
                    .get_children()
                    .into_iter()
                    .flatten()
                    .map(|child| text_node(child.as_ref()))
                    .collect()
            };
            if !content.is_empty() {
                let start = text.len();
                text.push_str(&content);
                spans.push((start..text.len(), child, span_style));
            }
        }
        for item in item::visual_items(&text) {
            let first = spans.partition_point(|(span, ..)| span.end <= item.bytes.start);
            let last = spans.partition_point(|(span, ..)| span.start < item.bytes.end);
            let rtl = item.level.is_rtl();
            for index in first..last {
                let index = if rtl {
                    last - 1 - (index - first)
                } else {
                    index
                };
                let (span, child, span_style) = &spans[index];
                let runs = groups.entry(index).or_default();
                let mut span_style = *span_style;
                span_style.opacity = 1.0;
                let content = span.start.max(item.bytes.start)..span.end.min(item.bytes.end);
                let start = advance;
                let first_cluster = cluster_count;
                let mut fragments = self.split(&text[content.clone()], span_style);
                if rtl {
                    fragments.reverse();
                }
                for (face, fragment) in fragments {
                    let range = content.start + fragment.start..content.start + fragment.end;
                    let run = if let Some(face) = face {
                        face.shape(
                            shaping_buffer(&text, range),
                            span_style,
                            advance,
                            item.direction(),
                            item.script(),
                        )?
                    } else {
                        let clusters = text[range].graphemes(true).count();
                        Run {
                            face: None,
                            glyphs: Vec::new(),
                            clusters,
                            advance: clusters as f32
                                * self.options.metrics.width
                                * span_style.font_size,
                            style: span_style,
                            decoration: None,
                        }
                    };
                    advance += run.advance;
                    let first = cluster_count;
                    cluster_count += run.clusters;
                    runs.push((first, run));
                }
                // The composer constrains a mixed-face cell on its inline span.
                // Its natural glyph advance must not displace subsequent cells.
                if content == *span {
                    advance = start
                        + length(
                            *child,
                            "textLength",
                            span_style.font_size,
                            span_style.viewport.0,
                            advance - start,
                        );
                }
                if let Some(decoration) = attribute(*child, "text-decoration") {
                    runs.push((
                        first_cluster,
                        Run::decoration(
                            start,
                            advance - start,
                            first_cluster..cluster_count,
                            decoration,
                            *child,
                            span_style,
                        )?,
                    ));
                }
            }
        }
        let x = length(node, "x", style.font_size, style.viewport.0, 0.0);
        let mut y = length(node, "y", style.font_size, style.viewport.1, 0.0);
        let desired = length(
            node,
            "textLength",
            style.font_size,
            style.viewport.0,
            advance,
        );
        let x = match attribute(node, "text-anchor") {
            Some("middle") => x - desired / 2.0,
            Some("end") => x - desired,
            _ => x,
        };
        if attribute(node, "dominant-baseline") == Some("central") {
            y += groups
                .values()
                .flatten()
                .map(|(_, run)| run)
                .find_map(|run| run.face.as_ref())
                .map_or(style.font_size * 0.32, |face| {
                    face.baseline_offset(style.font_size)
                });
        }
        let spacing = if cluster_count > 1 {
            (desired - advance) / (cluster_count - 1) as f32
        } else {
            0.0
        };
        for (index, runs) in groups {
            with_opacity(pixmap, spans[index].2.opacity, |target| {
                for (first, mut run) in runs {
                    if let Some(decoration) = &mut run.decoration {
                        decoration.clusters.end =
                            decoration.clusters.end.min(cluster_count.saturating_sub(1));
                    }
                    run.draw(target, x, y, spacing, first)?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    fn split(&self, text: &str, style: Style<'_>) -> Vec<(Option<Rc<Face>>, Range<usize>)> {
        let mut runs = Vec::new();
        let mut active: Option<Rc<Face>> = None;
        let mut start = 0;
        for (index, grapheme) in text.grapheme_indices(true) {
            let face = self.select(grapheme, style);
            let same_face = match (&active, &face) {
                (Some(active), Some(face)) => Rc::ptr_eq(active, face),
                (None, None) => true,
                _ => false,
            };
            if index > 0 && !same_face {
                runs.push((active, start..index));
                start = index;
            }
            active = face;
        }
        if !text.is_empty() {
            runs.push((active, start..text.len()));
        }
        runs
    }

    fn select(&self, grapheme: &str, style: Style<'_>) -> Option<Rc<Face>> {
        let weight = FontWeight::Fixed(style.weight);
        let slant = if style.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        };
        let families = style.font_families.unwrap_or(&self.options.family);
        let resolved = resolve_face(
            families.iter().map(String::as_str),
            (weight, slant),
            |face| {
                face.unicode_range.as_ref().is_none_or(|range| {
                    grapheme
                        .chars()
                        .all(|ch| shaping_control(ch) || range.contains(ch))
                })
            },
            self.options,
            |index| self.faces[index].supports(grapheme, style.font_size),
            |family| self.system_face(family, grapheme, style),
            || {
                self.system.find_fallback(families, |id| {
                    self.load_system_face(id, grapheme, style.font_size)
                })
            },
        );
        match resolved {
            Some(ResolvedFace::Configured(index)) => Some(Rc::clone(&self.faces[index])),
            Some(ResolvedFace::System(face)) => Some(face),
            fallback => {
                let mut unresolved = self.unresolved.borrow_mut();
                for ch in grapheme.chars().filter(|ch| !ch.is_whitespace()) {
                    if unresolved.insert(ch) {
                        log::warn!("font not found for character {ch:2} ({ch:?})");
                    }
                }
                match fallback {
                    Some(ResolvedFace::Replacement(index)) => Some(Rc::clone(&self.faces[index])),
                    _ => None,
                }
            }
        }
    }

    fn system_face(&self, name: &str, grapheme: &str, style: Style<'_>) -> Option<Rc<Face>> {
        self.system
            .find_map(name, style.weight, style.italic, |id| {
                self.load_system_face(id, grapheme, style.font_size)
            })
    }

    fn load_system_face(&self, id: fontdb::ID, text: &str, size: f32) -> Option<Rc<Face>> {
        let mut faces = self.system_faces.borrow_mut();
        if let Some(cached) = faces.get(&id) {
            return cached
                .as_ref()
                .filter(|face| face.supports(text, size))
                .cloned();
        }

        // Borrow the mapped font for coverage checks. A system collection can
        // be large, and a face without coverage never needs to be copied.
        let (bytes, index) = self.system.database().with_face_data(id, |bytes, index| {
            let font = FontRef::from_index(bytes, index).ok()?;
            Face::supports_font(&font, text, size).then(|| (bytes.to_vec(), index))
        })??;
        let face = Face::new(bytes, index).ok().map(Rc::new);
        faces.insert(id, face.clone());
        face
    }
}

fn shaping_buffer(text: &str, range: Range<usize>) -> Buffer {
    let mut buffer = Buffer::new();
    buffer.push_str(&text[range.clone()]);
    buffer.set_pre_context(&text[..range.start]);
    buffer.set_post_context(&text[range.end..]);
    buffer
}

fn text_node(node: &dyn Node) -> String {
    if node.get_attributes().is_none() {
        node.to_string()
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
    } else {
        String::new()
    }
}

struct Run<'a> {
    face: Option<Rc<Face>>,
    glyphs: Vec<PositionedGlyph>,
    clusters: usize,
    advance: f32,
    style: Style<'a>,
    decoration: Option<Decoration>,
}

struct PositionedGlyph {
    id: GlyphId,
    x: f32,
    y: f32,
    cluster: usize,
}

fn shaping_control(ch: char) -> bool {
    matches!(ch, '\u{200c}' | '\u{200d}' | '\u{fe0e}' | '\u{fe0f}')
}

impl Face {
    fn new(bytes: Vec<u8>, index: u32) -> anyhow::Result<Self> {
        let bytes = Arc::new(bytes);
        let shared: Arc<dyn AsRef<[u8]> + Send + Sync> = bytes.clone();
        FontRef::from_index(&bytes, index).context("invalid outline font")?;
        let font = Font::new(shared, index).context("invalid shaping font")?;
        Ok(Self { bytes, index, font })
    }

    fn font_ref(&self) -> FontRef<'_> {
        FontRef::from_index(&self.bytes, self.index).expect("validated raster font")
    }

    fn supports(&self, text: &str, size: f32) -> bool {
        Self::supports_font(&self.font_ref(), text, size)
    }

    fn supports_font(font: &FontRef<'_>, text: &str, size: f32) -> bool {
        let cmap = font.charmap();
        let outlines = font.outline_glyphs();
        let bitmaps = font.bitmap_strikes();
        let color = font.colr().ok();
        text.chars().all(|character| {
            if shaping_control(character) {
                return true;
            }
            cmap.map(character).is_some_and(|glyph| {
                character.is_whitespace()
                    || bitmaps.glyph_for_size(Size::new(size), glyph).is_some()
                    || color
                        .as_ref()
                        .is_some_and(|table| table.v0_base_glyph(glyph).is_some())
                    || (outlines.get(glyph).is_some()
                        && !color
                            .as_ref()
                            .is_some_and(|table| table.v1_base_glyph(glyph).is_some()))
            })
        })
    }

    fn baseline_offset(&self, size: f32) -> f32 {
        let font = self.font_ref();
        let metrics = font.metrics(Size::new(size), LocationRef::default());
        (metrics.ascent + metrics.descent) / 2.0
    }

    fn shape<'a>(
        self: &Rc<Self>,
        mut buffer: Buffer,
        style: Style<'a>,
        origin: f32,
        direction: Direction,
        script: Option<Script>,
    ) -> anyhow::Result<Run<'a>> {
        let synthesis = FaceAppearance::new(&self.font_ref(), style);
        let instance = self
            .font
            .instance_builder()
            .variations(synthesis.axes)
            .build();
        let shaper = ShaperFont::new(&instance).with_scale((style.font_size * 64.0).round() as i32);
        buffer.set_direction(direction);
        buffer.set_script(script);
        buffer.guess_segment_properties();
        harfrust::shape(&shaper, &mut buffer, ShapeOptions::new())?;
        let mut cursor = 0.0;
        let mut clusters = 0;
        let mut previous_cluster = None;
        let glyphs = buffer
            .glyph_infos()
            .iter()
            .zip(buffer.glyph_positions())
            .map(|(info, position)| {
                if previous_cluster != Some(info.cluster) {
                    clusters += 1;
                    previous_cluster = Some(info.cluster);
                }
                let glyph = PositionedGlyph {
                    id: GlyphId::new(info.glyph_id),
                    x: origin + cursor + position.x_offset as f32 / 64.0,
                    y: -position.y_offset as f32 / 64.0,
                    cluster: clusters - 1,
                };
                cursor += position.x_advance as f32 / 64.0;
                glyph
            })
            .collect();
        Ok(Run {
            face: Some(Rc::clone(self)),
            glyphs,
            clusters,
            advance: cursor,
            style,
            decoration: None,
        })
    }
}

struct FaceAppearance {
    axes: [(&'static str, f32); 3],
    slant: f32,
    stroke_width: f32,
}

impl FaceAppearance {
    fn new(font: &FontRef<'_>, style: Style<'_>) -> Self {
        let attributes = Attributes::new(font);
        let axes = font.axes();
        let weight = f32::from(style.weight);
        let heaviest = axes
            .get_by_tag(Tag::new(b"wght"))
            .map_or(attributes.weight.value(), |axis| axis.max_value());
        let italic_axis = axes
            .get_by_tag(Tag::new(b"ital"))
            .is_some_and(|axis| axis.max_value() >= 1.0);
        let slant_axis = axes
            .get_by_tag(Tag::new(b"slnt"))
            .filter(|axis| axis.min_value() < 0.0);
        let oblique = if style.italic && !italic_axis {
            slant_axis
                .as_ref()
                .map_or(0.0, |axis| (-14.0_f32).max(axis.min_value()))
        } else {
            0.0
        };
        let slant = if style.italic
            && attributes.style == FaceStyle::Normal
            && !italic_axis
            && oblique == 0.0
        {
            -0.25
        } else {
            0.0
        };
        let embolden = if weight >= 600.0 && heaviest < 600.0 {
            0.035
        } else {
            0.0
        };
        // Keep the base stem adjustment and add weight only for a regular-face fallback.
        Self {
            axes: [
                ("wght", weight),
                ("ital", f32::from(style.italic)),
                ("slnt", oblique),
            ],
            slant,
            stroke_width: style.font_size * (0.027 + embolden),
        }
    }
}

impl<'a> Run<'a> {
    fn decoration(
        start: f32,
        width: f32,
        clusters: std::ops::Range<usize>,
        kind: &str,
        node: &dyn Node,
        mut style: Style<'a>,
    ) -> anyhow::Result<Self> {
        if let Some(value) = attribute(node, "text-decoration-color") {
            style.fill = color(value)?.map(Brush::Solid);
        }
        Ok(Self {
            face: None,
            glyphs: Vec::new(),
            clusters: 0,
            advance: 0.0,
            style,
            decoration: Some(Decoration {
                start,
                width,
                clusters,
                strike: kind == "line-through",
                underline: match attribute(node, "text-decoration-style") {
                    Some("double") => Underline::Double,
                    Some("dotted") => Underline::Dotted,
                    Some("dashed") => Underline::Dashed,
                    Some("wavy") => Underline::Wavy,
                    _ => Underline::Solid,
                },
            }),
        })
    }

    fn draw(
        self,
        pixmap: &mut Pixmap,
        x: f32,
        y: f32,
        spacing: f32,
        first_cluster: usize,
    ) -> anyhow::Result<()> {
        let style = self.style;
        let Some(paint) = style.text_paint()? else {
            return Ok(());
        };
        if let Some(mut decoration) = self.decoration {
            decoration.start += decoration.clusters.start as f32 * spacing;
            decoration.width += decoration
                .clusters
                .end
                .saturating_sub(decoration.clusters.start) as f32
                * spacing;
            decoration.draw(pixmap, &paint, style, (x, y));
        }
        let Some(face) = self.face else { return Ok(()) };
        let font = face.font_ref();
        let outlines = font.outline_glyphs();
        let bitmaps = font.bitmap_strikes();
        let colr = font.colr().ok();
        let palettes = font.color_palettes();
        let palette = palettes.get(0);
        let size = Size::new(style.font_size);
        let synthesis = FaceAppearance::new(&font, style);
        let location = font.axes().location(synthesis.axes);
        let device_size = Size::new(style.font_size * style.transform.get_scale().1);
        let slant = Transform::from_skew(synthesis.slant, 0.0);
        for PositionedGlyph {
            id,
            x: dx,
            y: dy,
            cluster,
        } in self.glyphs
        {
            let dx = x + dx + (first_cluster + cluster) as f32 * spacing;
            let dy = y + dy;
            let origin = style.transform.pre_translate(dx, dy).pre_concat(slant);
            let transform = origin.pre_scale(1.0, -1.0);
            let draw = || DrawSettings::unhinted(size, LocationRef::from(&location));
            if let Some(bitmap) = bitmaps.glyph_for_size(device_size, id) {
                if matches!(bitmap.data, BitmapData::Mask(_))
                    && draw_outline(
                        pixmap,
                        &outlines,
                        id,
                        draw(),
                        &paint,
                        transform,
                        synthesis.stroke_width,
                    )?
                {
                    continue;
                }
                let (image, opacity) = bitmap_image(&bitmap, &paint, style.fill_opacity)?;
                let ppem = font.head().map_or(0, |head| head.units_per_em());
                let transform = origin.pre_concat(bitmap_transform(&bitmap, style.font_size, ppem));
                draw_bitmap(pixmap, image, opacity, transform)?;
                continue;
            }
            if let Some(table) = &colr
                && let Some(layers) = table.v0_base_glyph(id)
                && let Some(palette) = &palette
            {
                for index in layers {
                    let (glyph, entry) =
                        table.v0_layer(index).context("invalid color glyph layer")?;
                    let mut layer_paint = paint.clone();
                    if entry != u16::MAX {
                        let color = palette
                            .colors()
                            .get(usize::from(entry))
                            .context("invalid color glyph palette entry")?;
                        let alpha = (f32::from(color.alpha()) * style.fill_opacity).round() as u8;
                        layer_paint.set_color(Color::from_rgba8(
                            color.red(),
                            color.green(),
                            color.blue(),
                            alpha,
                        ));
                    }
                    draw_outline(
                        pixmap,
                        &outlines,
                        glyph.into(),
                        draw(),
                        &layer_paint,
                        transform,
                        0.0,
                    )?;
                }
                continue;
            }
            draw_outline(
                pixmap,
                &outlines,
                id,
                draw(),
                &paint,
                transform,
                synthesis.stroke_width,
            )?;
        }
        Ok(())
    }
}

fn draw_bitmap(
    target: &mut Pixmap,
    mut image: Pixmap,
    opacity: f32,
    mut transform: Transform,
) -> anyhow::Result<()> {
    let mut paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    loop {
        let width = image.width();
        let height = image.height();
        let sx = transform.sx.hypot(transform.ky);
        let sy = transform.kx.hypot(transform.sy);
        let half = |length: u32, scale| {
            if scale < 0.5 {
                length.div_ceil(2)
            } else {
                length
            }
        };
        let next_width = half(width, sx);
        let next_height = half(height, sy);
        if (next_width, next_height) == (width, height) {
            break;
        }

        // Bilinear samples at most two source pixels along each axis. Reduce
        // in stages so a large reduction still includes fine glyph details.
        let mut reduced =
            Pixmap::new(next_width, next_height).context("could not reduce bitmap glyph")?;
        let rx = next_width as f32 / width as f32;
        let ry = next_height as f32 / height as f32;
        reduced.draw_pixmap(
            0,
            0,
            image.as_ref(),
            &paint,
            Transform::from_scale(rx, ry),
            None,
        );
        transform = transform.pre_scale(rx.recip(), ry.recip());
        image = reduced;
    }
    paint.opacity = opacity;
    target.draw_pixmap(0, 0, image.as_ref(), &paint, transform, None);
    Ok(())
}

fn bitmap_transform(bitmap: &BitmapGlyph<'_>, size: f32, units_per_em: u16) -> Transform {
    let sx = size / bitmap.ppem_x;
    let sy = size / bitmap.ppem_y;
    let font_scale = Size::new(size).linear_scale(units_per_em);
    let y = bitmap.inner_bearing_y
        + match bitmap.placement_origin {
            Origin::TopLeft => 0.0,
            Origin::BottomLeft => bitmap.height as f32,
        };
    Transform::from_translate(
        sx * bitmap.inner_bearing_x + font_scale * bitmap.bearing_x,
        -sy * y - font_scale * bitmap.bearing_y,
    )
    .pre_scale(sx, sy)
}

fn bitmap_image(
    bitmap: &BitmapGlyph<'_>,
    paint: &Paint<'_>,
    opacity: f32,
) -> anyhow::Result<(Pixmap, f32)> {
    let allocate = || Pixmap::new(bitmap.width, bitmap.height).context("invalid bitmap glyph size");
    match &bitmap.data {
        BitmapData::Png(bytes) => Ok((Pixmap::decode_png(bytes)?, opacity)),
        BitmapData::Bgra(bytes) => {
            let mut image = allocate()?;
            let (pixels, extra) = bytes.as_chunks::<4>();
            anyhow::ensure!(
                extra.is_empty() && pixels.len() == image.pixels().len(),
                "invalid BGRA glyph size"
            );
            for (target, &[b, g, r, a]) in image.pixels_mut().iter_mut().zip(pixels) {
                *target = PremultipliedColorU8::from_rgba(r, g, b, a)
                    .context("invalid premultiplied bitmap glyph color")?;
            }
            Ok((image, opacity))
        }
        BitmapData::Mask(mask) => {
            let mut image = allocate()?;
            let mut alpha = vec![0; image.pixels().len()];
            mask.decode_to_slice(bitmap.width, bitmap.height, &mut alpha)
                .map_err(|error| anyhow!("invalid bitmap glyph mask: {error:?}"))?;
            for (pixel, alpha) in image.pixels_mut().iter_mut().zip(alpha) {
                *pixel = ColorU8::from_rgba(0, 0, 0, alpha).premultiply();
            }
            // The paint already carries the opacity for a monochrome glyph.
            tint_coverage(&mut image, paint);
            Ok((image, 1.0))
        }
    }
}

fn draw_outline(
    pixmap: &mut Pixmap,
    outlines: &OutlineGlyphCollection<'_>,
    id: GlyphId,
    settings: DrawSettings<'_>,
    paint: &Paint<'_>,
    transform: Transform,
    stroke_width: f32,
) -> anyhow::Result<bool> {
    if let Some(outline) = outlines.get(id) {
        let mut pen = Pen(PathBuilder::new());
        outline.draw(settings, &mut pen)?;
        if let Some(path) = pen.0.finish() {
            if stroke_width > 0.0 {
                draw_expanded_outline(pixmap, &path, paint, transform, stroke_width)?;
            } else {
                pixmap.fill_path(&path, paint, FillRule::Winding, transform, None);
            }
            return Ok(true);
        }
    }
    Ok(false)
}

fn draw_expanded_outline(
    pixmap: &mut Pixmap,
    path: &Path,
    paint: &Paint<'_>,
    transform: Transform,
    stroke_width: f32,
) -> anyhow::Result<()> {
    let canvas = IntRect::from_xywh(0, 0, pixmap.width(), pixmap.height())
        .context("invalid PNG canvas dimensions")?;
    let Some(bounds) = path
        .bounds()
        .outset(stroke_width, stroke_width)
        .and_then(|bounds| bounds.transform(transform))
        .and_then(|bounds| bounds.round_out())
        .and_then(|bounds| bounds.intersect(&canvas))
    else {
        return Ok(());
    };
    let mut glyph =
        Pixmap::new(bounds.width(), bounds.height()).context("invalid PNG glyph dimensions")?;
    let transform = transform.post_translate(-(bounds.x() as f32), -(bounds.y() as f32));
    let coverage = Paint::default();
    glyph.fill_path(path, &coverage, FillRule::Winding, transform, None);
    glyph.stroke_path(
        path,
        &coverage,
        &Stroke {
            width: stroke_width,
            line_join: LineJoin::Round,
            ..Stroke::default()
        },
        transform,
        None,
    );

    // Increase contrast around half coverage while retaining antialiased edges.
    for pixel in glyph.pixels_mut() {
        *pixel = ColorU8::from_rgba(0, 0, 0, sharpen_coverage(pixel.alpha())).premultiply();
    }

    tint_coverage(&mut glyph, paint);
    pixmap.draw_pixmap(
        bounds.x(),
        bounds.y(),
        glyph.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    Ok(())
}

fn tint_coverage(glyph: &mut Pixmap, paint: &Paint<'_>) {
    // Apply the text color and opacity once to the combined coverage.
    let mut tint = paint.clone();
    tint.blend_mode = BlendMode::SourceIn;
    glyph.fill_rect(
        Rect::from_xywh(0.0, 0.0, glyph.width() as f32, glyph.height() as f32).unwrap(),
        &tint,
        Transform::identity(),
        None,
    );
}

fn sharpen_coverage(coverage: u8) -> u8 {
    let alpha = f32::from(coverage) / 255.0;
    let sharpened = alpha + 0.85 * alpha * (1.0 - alpha) * (2.0 * alpha - 1.0);
    (sharpened * 255.0).round() as u8
}

struct Decoration {
    start: f32,
    width: f32,
    clusters: std::ops::Range<usize>,
    strike: bool,
    underline: Underline,
}

enum Underline {
    Solid,
    Double,
    Dotted,
    Dashed,
    Wavy,
}

impl Decoration {
    fn draw(self, pixmap: &mut Pixmap, paint: &Paint<'_>, style: Style<'_>, (x, y): (f32, f32)) {
        let thickness = (style.font_size / 16.0).max(0.6);
        let x = x + self.start;
        let y = y + style.font_size * if self.strike { -0.30 } else { 0.10 };
        let line = |pixmap: &mut Pixmap, y| {
            if let Some(rect) = Rect::from_xywh(x, y, self.width, thickness) {
                pixmap.fill_rect(rect, paint, style.transform, None);
            }
        };
        let mut path = PathBuilder::new();
        let mut stroke = Stroke {
            width: thickness,
            ..Stroke::default()
        };
        path.move_to(x, y);
        match self.underline {
            Underline::Solid => return line(pixmap, y),
            Underline::Double => {
                line(pixmap, y - thickness);
                return line(pixmap, y + thickness);
            }
            Underline::Wavy => {
                let end = x + self.width;
                let period = 4.0 * thickness;
                let segments = (self.width / period).ceil().max(1.0) as usize;
                for index in 0..segments {
                    let left = x + index as f32 * period;
                    let right = (left + period).min(end);
                    let amplitude = if index % 2 == 0 {
                        thickness
                    } else {
                        -thickness
                    };
                    path.quad_to((left + right) / 2.0, y + 2.0 * amplitude, right, y);
                }
            }
            Underline::Dashed => {
                path.line_to(x + self.width, y);
                stroke.dash = StrokeDash::new(vec![3.0 * thickness, 2.0 * thickness], 0.0);
            }
            Underline::Dotted => {
                path.line_to(x + self.width, y);
                stroke.line_cap = LineCap::Round;
                stroke.dash = StrokeDash::new(vec![0.0, 2.0 * thickness], 0.0);
            }
        }
        if let Some(path) = path.finish() {
            pixmap.stroke_path(&path, paint, &stroke, style.transform, None);
        }
    }
}

struct Pen(PathBuilder);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.quad_to(cx, cy, x, y);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.cubic_to(a, b, c, d, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

#[cfg(test)]
mod tests;
