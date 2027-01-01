use crate::font::{FontMatcher, family_covers_glyph};
use std::{borrow::Cow, collections::HashSet};

use csscolorparser::Color;
use indexmap::IndexSet;
use svgkit::{Node, node::element};
use termwiz::{
    cell::{CellAttributes, Intensity, Underline},
    color::ColorAttribute,
    surface::{Line, Surface, line::CellRef},
};

use super::{
    Result,
    font::{css_family_list, font_params, svg_weight},
    resources::{RoundToPrecision, background_opacity, container, xml_text},
};
use crate::render::{FontStyle, FontWeight, PaintOptions, glyphs, tracing};

mod glyph;
mod palette;

use glyph::{build_glyph_group, build_svg_path, subdivide};
use palette::{ColorStyleId, PaletteBuilder};

/// Reuses equal groups by reference, so that several renderings placed in one document can share them.
pub trait SharedDefinitions {
    /// Returns a reference to the group, defining it once.
    fn share(&mut self, group: element::Group) -> element::Use;
}

/// The parts of a rendered terminal screen, which the caller puts together into a document.
pub struct Layers {
    /// The terminal screen.
    pub screen: Screen,
    pub(in crate::render) palette: Vec<(String, String)>,
    /// Indices of the font faces that the screen uses.
    pub font_faces: HashSet<usize>,
}

/// The terminal screen and its default background.
pub struct Screen {
    size: (f32, f32),
    font_size: f32,
    font_family: String,
    inline_palette: String,
    background: element::Rectangle,
    content: element::SVG,
}

impl Screen {
    /// Returns the size of the screen, in pixels.
    pub fn size(&self) -> (f32, f32) {
        self.size
    }

    /// Returns the screen element, with its default background if `background` is set.
    ///
    /// Inside a window, `top` is the vertical origin of the screen in it.
    pub fn into_svg(self, background: bool, top: Option<f32>) -> element::SVG {
        let mut svg = element::SVG::new()
            .set("font-size", self.font_size)
            .set("font-family", self.font_family);
        if !self.inline_palette.is_empty() {
            svg.assign("style", self.inline_palette);
        }
        if background {
            svg = svg.add(self.background);
        }
        svg = svg.add(self.content).set("class", TERMINAL_CLASS);
        if let Some(top) = top {
            svg = svg
                .set("width", self.size.0)
                .set("height", self.size.1)
                .set("y", top);
            svg.unassign("xmlns");
        }
        svg
    }
}
/// Class of the terminal screen element.
pub(in crate::render) const TERMINAL_CLASS: &str = "terminal";

/// Termwiz scans from the start for each lookup. Index visible cells once
/// for tracing and text layout, leaving wide character continuations empty.
struct IndexedLine<'a> {
    cells: Vec<Option<CellRef<'a>>>,
}

impl<'a> IndexedLine<'a> {
    fn new(line: &'a Line) -> Self {
        let mut cells = vec![None; line.len()];
        for cell in line.visible_cells() {
            cells[cell.cell_index()] = Some(cell);
        }
        Self { cells }
    }

    fn get_cell(&self, column: usize) -> Option<CellRef<'a>> {
        self.cells.get(column).copied().flatten()
    }
}

pub(super) fn screen_width(
    columns: usize,
    advance: f32,
    size: f32,
    fp: u8,
    pad: crate::render::Padding,
) -> (f32, f32) {
    let em = (columns as f32 * advance.r2p(fp)).r2p(fp);
    (em, ((em * size).r2p(fp) + pad.left + pad.right).r2p(fp))
}

pub(super) fn paint(
    opt: &PaintOptions,
    bg: &Color,
    fg: &Color,
    surface: &Surface,
    mut shared: Option<&mut dyn SharedDefinitions>,
    match_font: FontMatcher,
) -> Result<(Layers, IndexSet<char>)> {
    let cfg = &opt.drawing;

    let fp = cfg.precision; // floating point precision
    let lh = cfg.line_height.r2p(fp); // line height in em
    let lh_p = (lh * opt.font.size).r2p(fp); // line height in pixels
    let fw = opt.font.metrics.width.r2p(fp); // font width in em
    let dimensions = surface.dimensions(); // surface dimensions in cells
    let pad = (cfg.padding * opt.font.size).r2p(fp);
    let (width_em, width) = screen_width(dimensions.0, fw, opt.font.size, fp, pad);
    let size = (
        // terminal surface size in em
        width_em,
        (dimensions.1 as f32 * lh).r2p(fp),
    );
    let size_p = (
        // terminal surface size in pixels
        (size.0 * opt.font.size).r2p(fp),
        (size.1 * opt.font.size).r2p(fp),
    );
    let tyo = ((lh + opt.font.metrics.descender + opt.font.metrics.ascender) / 2.0).r2p(fp); // text y-offset in em

    let mut palette = PaletteBuilder::new(*bg, *fg, &opt.theme, cfg.uses_palette_variables());

    let mut background = element::Rectangle::new()
        .set("width", "100%")
        .set("height", "100%")
        .set("fill", palette.bg(ColorAttribute::Default));
    if let Some(opacity) = background_opacity(cfg) {
        background = background.set("fill-opacity", opacity);
    }

    let mut used_font_faces = HashSet::new();
    let mut has_padding = false;
    let mut can_trim = cfg.trim_font_families;

    let mut group = element::Group::new();

    let default_weight = opt.font.weights.normal;
    if default_weight != FontWeight::Normal {
        group = group.set("font-weight", svg_weight(default_weight));
    }

    let resolve_opacity = |attrs: &CellAttributes| {
        if attrs.intensity() == Intensity::Half && cfg.faint_opacity.f32() < 1.0 {
            cfg.faint_opacity.f32()
        } else {
            1.0
        }
    };

    let lines = surface.screen_lines();
    let indexed: Vec<_> = lines.iter().map(|line| IndexedLine::new(line)).collect();

    let shapes = tracing::trace(dimensions.0, dimensions.1, |x, y| {
        palette.cell_background(indexed[y].get_cell(x)?.attrs(), cfg.bold_is_bright)
    });

    let mut bg_group = element::Group::new();
    if let Some(stroke) = opt.drawing.stroke {
        bg_group = bg_group.set("stroke-width", stroke.r2p(fp));
    }

    for shape in shapes {
        let mut d = String::new();

        for contour in &shape.path {
            if !d.is_empty() {
                d.push(' ');
            }

            build_svg_path(
                &mut d,
                contour,
                |x| (x as f32 * fw).r2p(fp),
                |y| (y as f32 * lh).r2p(fp),
            );
        }

        let color = shape.key;
        let mut path = element::Path::new().set("fill", color.clone()).set("d", d);
        if cfg.stroke.is_some() {
            path = path.set("stroke", color);
        }

        bg_group = bg_group.add(path);
    }

    let mut shapes = container()
        .set("viewBox", format!("0 0 {w} {h}", w = size.0, h = size.1))
        .set("width", format!("{}", size_p.0))
        .set("height", format!("{}", size_p.1))
        .add(bg_group);

    let cell = glyphs::Cell {
        width: fw,
        height: lh,
    };
    let glyph_group = build_glyph_group(&indexed, dimensions.0, cell, cfg, |attrs| {
        (
            palette.text(attrs, cfg.bold_is_bright),
            resolve_opacity(attrs),
        )
    });
    if let Some(glyph_group) = glyph_group {
        shapes = shapes.add(glyph_group);
    }

    group = group.add(shapes);

    let mut unresolved = IndexSet::new();

    for (row, (line, cells)) in lines.iter().zip(&indexed).enumerate() {
        if line.is_whitespace() {
            continue;
        }

        let mut sl = container()
            .set("y", format!("{}", (row as f32 * lh_p).r2p(fp)))
            .set("width", format!("{}", size_p.0))
            .set("height", format!("{lh_p}"))
            .set("overflow", "hidden");

        let mut tl = element::Text::new("")
            .set("y", format!("{tyo}em"))
            .set("xml:space", "preserve");

        let mut cursor = SpanCursor::new();

        for cluster in line.cluster(None) {
            if cluster.text.trim().is_empty() {
                continue;
            }

            for glyph::Subcluster {
                text,
                mut range,
                mixed_face,
            } in subdivide(cells, &cluster, &opt.font, cfg.builtin_glyphs, match_font)
            {
                // A space keeps the cell of a dropped character, so the text after it keeps its column.
                let text = xml_text(text, "terminal text", " ");
                if text.trim().is_empty() {
                    continue;
                }

                let mut span = element::TSpan::new(&*text);

                let x = range.start;
                let padding = cursor.padding(x);
                if padding > 0 {
                    has_padding = true;
                    tl = tl.add(element::TSpan::new(" ".repeat(padding)));
                }

                if cells.get_cell(x).is_some_and(|cell| cell.width() > 1) {
                    // Make width invalid to force space padding before the next span.
                    // This is needed because characters with width > 1 are not monospaced and can overlap
                    // with the next character.
                    range.end = range.start + 1;
                }

                let color = palette.text(&cluster.attrs, cfg.bold_is_bright);

                let opacity = resolve_opacity(&cluster.attrs);
                if opacity < 1.0 {
                    span.assign("opacity", opacity.r2p(fp));
                }

                if color != ColorStyleId::DefaultForeground {
                    span.assign("fill", color);
                }

                let (weight, style) = font_params(&cluster.attrs, &opt.font);

                if weight != default_weight {
                    span.assign("font-weight", svg_weight(weight));
                }

                if style == FontStyle::Italic {
                    span.assign("font-style", "italic");
                }

                if cluster.attrs.underline() != Underline::None {
                    span.assign("text-decoration", "underline");
                } else if cluster.attrs.strikethrough() {
                    span.assign("text-decoration", "line-through");
                }

                if let Some(color) = palette.underline(cluster.attrs.underline_color()) {
                    span.assign("text-decoration-color", color.to_css_hex().to_string());
                }

                let underline_style = match cluster.attrs.underline() {
                    Underline::Single => Some("solid"),
                    Underline::Double => Some("double"),
                    Underline::Curly => Some("wavy"),
                    Underline::Dotted => Some("dotted"),
                    Underline::Dashed => Some("dashed"),
                    Underline::None => None,
                };
                if let Some(style) = underline_style {
                    span.assign("text-decoration-style", style);
                }

                // Characters were replaced, so the text no longer fills its cells the way the font would.
                let mut text_length_needed = matches!(text, Cow::Owned(_));

                for ch in text.chars() {
                    if let Some(i) = match_font(ch, weight, style, &opt.font) {
                        log::trace!(
                            "character {ch:>8?} with weight={weight:>8?} style={style:>8?}: requires font #{i:02}"
                        );
                        if used_font_faces.insert(i) {
                            log::debug!(
                                "using font face #{i:02} because it is required at least by character {ch:?} with weight={weight:?} style={style:?}",
                            );
                        }
                        can_trim = can_trim && family_covers_glyph(&opt.font, i, ch, weight, style);
                        let face = &opt.font.faces[i];
                        // An earlier family may be installed at the point of display.
                        if !face.metrics_match || opt.font.family.first() != Some(&face.family) {
                            text_length_needed = true;
                        }
                    } else {
                        unresolved.insert(ch);
                        text_length_needed = true;
                    }
                }

                if text_length_needed && !mixed_face {
                    sl.append(tl);
                    sl.append(
                        element::Text::new("")
                            .set("x", format!("{}em", (x as f32 * fw).r2p(fp)))
                            .set("y", format!("{tyo}em"))
                            .set("xml:space", "preserve")
                            .set(
                                "textLength",
                                format!("{}em", (range.len() as f32 * fw).r2p(fp)),
                            )
                            .add(span),
                    );
                    // Reset to 0 so space padding accounts for the full offset from
                    // the new text element's implicit x=0 start.
                    cursor.reset();
                    tl = element::Text::new("")
                        .set("y", format!("{tyo}em"))
                        .set("xml:space", "preserve");
                } else {
                    // Keep adjacent letters in one shaping context while reserving
                    // the cell's width if no single primary face covers it.
                    if mixed_face {
                        span.assign("textLength", format!("{}em", fw.r2p(fp)));
                    }
                    tl = tl.add(span);
                    cursor.advance(x, range.len());
                }
            }
        }

        sl = sl.add(tl);
        group = if let Some(shared) = &mut shared {
            group.add(shared.share(element::Group::new().add(sl)))
        } else {
            group.add(sl)
        };
    }

    let content = container()
        .set("x", format!("{}", pad.left))
        .set("y", format!("{}", pad.top))
        .set("fill", palette.fg(ColorAttribute::Default))
        .add(group);

    let height = (size_p.1 + pad.top + pad.bottom).r2p(fp);

    // A linked face or a missing glyph may need a viewer-side fallback.
    let used = used_font_faces.iter().map(|&i| &opt.font.faces[i]);
    // Padding spans inherit the terminal defaults. Their face must also be emitted.
    let padding_covered = !has_padding
        || match_font(' ', default_weight, FontStyle::Normal, &opt.font).is_some_and(|i| {
            used_font_faces.contains(&i)
                && family_covers_glyph(&opt.font, i, ' ', default_weight, FontStyle::Normal)
        });
    let trim = can_trim
        && padding_covered
        && unresolved.is_empty()
        && !used_font_faces.is_empty()
        && used
            .clone()
            .all(|face| face.url.starts_with("data:") && opt.font.family.contains(&face.family));
    let families = opt
        .font
        .family
        .iter()
        // Viewers may block embedded fonts even when they cover every glyph.
        .filter(|family| {
            !trim
                || family.eq_ignore_ascii_case("monospace")
                || used.clone().any(|face| &face.family == *family)
        });
    let font_family_list = xml_text(&css_family_list(families), "font family", "").into_owned();

    let mut palette = palette.variables();
    let mut inline_palette = String::new();
    if cfg.uses_inline_palette() {
        for (name, color) in palette.drain(..) {
            inline_palette.push_str(&name);
            inline_palette.push(':');
            inline_palette.push_str(&color);
            inline_palette.push(';');
        }
    }

    Ok((
        Layers {
            palette,
            font_faces: used_font_faces,
            screen: Screen {
                size: (width, height),
                font_size: opt.font.size.r2p(fp),
                font_family: font_family_list,
                inline_palette,
                background,
                content,
            },
        },
        unresolved,
    ))
}
/// Tracks the current column position within a text element and computes
/// the number of space characters needed to pad to a target column.
///
/// Used during SVG rendering to position tspan elements via natural text flow
/// (space padding) rather than explicit x-coordinate attributes, so that all
/// text flows at the font's actual advance width regardless of metrics assumptions.
struct SpanCursor {
    pos: usize,
}

impl SpanCursor {
    fn new() -> Self {
        Self { pos: 0 }
    }

    /// Returns the number of padding spaces needed to reach column `x` from the current position.
    fn padding(&self, x: usize) -> usize {
        x.saturating_sub(self.pos)
    }

    /// Advances the cursor past a span of `len` columns starting at column `x`.
    fn advance(&mut self, x: usize, len: usize) {
        self.pos = x + len;
    }

    /// Resets the cursor to column 0 after a textLength break.
    ///
    /// After emitting a textLength-constrained text element, the next text element
    /// starts at x=0, so the cursor must reset to account for the full offset
    /// via space padding.
    fn reset(&mut self) {
        self.pos = 0;
    }
}

#[cfg(test)]
mod tests;
