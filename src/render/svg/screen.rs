use std::{
    borrow::Cow,
    collections::{BTreeMap, HashSet},
    ops::Range,
    rc::Rc,
};

use askama::Template;
use csscolorparser::Color;
use indexmap::IndexSet;
use svg::{Node, node::element};
use termwiz::{
    cell::{CellAttributes, Intensity, Underline},
    cellcluster::CellCluster,
    color::{ColorAttribute, SrgbaTuple},
    surface::{Line, Surface, line::CellRef},
};

use super::{
    Result,
    font::{find_matching_font, font_params, svg_weight},
    resources::{RoundToPrecision, background_opacity, container, xml_text},
};
use crate::render::{FontStyle, FontWeight, PaintOptions, Theme, glyphs, tracing};

/// Reuses equal groups by reference, so that several renderings placed in one document can share them.
pub trait SharedDefinitions {
    /// Returns a reference to the group, defining it once.
    fn share(&mut self, group: element::Group) -> element::Use;
}

/// The parts of a rendered terminal screen, which the caller puts together into a document.
pub struct Layers {
    /// The terminal screen.
    pub screen: Screen,
    /// Style rules of the palette.
    pub style: String,
    /// Indices of the font faces that the screen uses.
    pub font_faces: HashSet<usize>,
}

/// The terminal screen and its default background.
pub struct Screen {
    size: (f32, f32),
    font_size: f32,
    font_family: String,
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
const TERMINAL_CLASS: &str = "terminal";

pub(super) fn paint(
    opt: &PaintOptions,
    bg: &Color,
    fg: &Color,
    surface: &Surface,
    class: Option<&str>,
    mut shared: Option<&mut dyn SharedDefinitions>,
) -> Result<Layers> {
    let cfg = &opt.drawing;

    let fp = cfg.precision; // floating point precision
    let lh = cfg.line_height.r2p(fp); // line height in em
    let lh_p = (lh * opt.font.size).r2p(fp); // line height in pixels
    let fw = opt.font.metrics.width.r2p(fp); // font width in em
    let dimensions = surface.dimensions(); // surface dimensions in cells
    let size = (
        // terminal surface size in em
        (dimensions.0 as f32 * fw).r2p(fp),
        (dimensions.1 as f32 * lh).r2p(fp),
    );
    let size_p = (
        // terminal surface size in pixels
        (size.0 * opt.font.size).r2p(fp),
        (size.1 * opt.font.size).r2p(fp),
    );
    let pad = (cfg.padding * opt.font.size).r2p(fp); // padding in pixels
    let tyo = ((lh + opt.font.metrics.descender + opt.font.metrics.ascender) / 2.0).r2p(fp); // text y-offset in em

    let mut palette = PaletteBuilder::new(*bg, *fg, opt.theme.clone(), cfg.var_palette);

    let mut background = element::Rectangle::new()
        .set("width", "100%")
        .set("height", "100%")
        .set("fill", palette.bg(ColorAttribute::Default));
    if let Some(opacity) = background_opacity(cfg) {
        background = background.set("fill-opacity", opacity);
    }

    let mut used_font_faces = HashSet::new();

    let mut group = element::Group::new();

    let default_weight = opt.font.weights.normal;
    if default_weight != FontWeight::Normal {
        group = group.set("font-weight", svg_weight(default_weight));
    }

    let resolve_fg = |palette: &mut PaletteBuilder, attrs: &CellAttributes| {
        let color = attrs.foreground();
        if cfg.bold_is_bright && attrs.intensity() == Intensity::Bold {
            palette.bright_fg(color)
        } else {
            palette.fg(color)
        }
    };

    let resolve_text = |palette: &mut PaletteBuilder, attrs: &CellAttributes| {
        if attrs.reverse() {
            palette.bg(attrs.background())
        } else {
            resolve_fg(palette, attrs)
        }
    };

    let resolve_opacity = |attrs: &CellAttributes| {
        if attrs.intensity() == Intensity::Half && cfg.faint_opacity.f32() < 1.0 {
            cfg.faint_opacity.f32()
        } else {
            1.0
        }
    };

    let resolve_bg = |palette: &mut PaletteBuilder, attrs: &CellAttributes| {
        if attrs.reverse() {
            Some(resolve_fg(palette, attrs))
        } else {
            let bg = attrs.background();
            if bg == ColorAttribute::Default {
                None
            } else {
                Some(palette.bg(bg))
            }
        }
    };

    let lines = surface.screen_lines();

    let shapes = tracing::trace(dimensions.0, dimensions.1, |x, y| {
        resolve_bg(&mut palette, lines[y].get_cell(x)?.attrs())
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
    let glyph_group = build_glyph_group(&lines, dimensions.0, cell, opt, |attrs| {
        (resolve_text(&mut palette, attrs), resolve_opacity(attrs))
    });
    if let Some(glyph_group) = glyph_group {
        shapes = shapes.add(glyph_group);
    }

    group = group.add(shapes);

    let mut unresolved = IndexSet::new();

    for (row, line) in lines.iter().enumerate() {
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

            for (text, mut range) in subdivide(line, &cluster, opt) {
                // A space keeps the cell of a dropped character, so the text after it keeps its column.
                let text = xml_text(text, "terminal text", " ");
                if text.trim().is_empty() {
                    continue;
                }

                let mut span = element::TSpan::new(&*text);

                let x = range.start;
                let padding = cursor.padding(x);
                if padding > 0 {
                    tl = tl.add(element::TSpan::new(" ".repeat(padding)));
                }

                if line.get_cell(x).map(|cell| cell.width()).unwrap_or(0) > 1 {
                    // Make width invalid to force space padding before the next span.
                    // This is needed because characters with width > 1 are not monospaced and can overlap
                    // with the next character.
                    range.end = range.start + 1;
                }

                let color = resolve_text(&mut palette, &cluster.attrs);

                let opacity = resolve_opacity(&cluster.attrs);
                if opacity < 1.0 {
                    span.assign("opacity", opacity.r2p(fp));
                }

                if color != ColorStyleId::DefaultForeground {
                    span.assign("fill", color);
                }

                let (weight, style) = font_params(&cluster.attrs, opt);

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

                if cluster.attrs.underline_color() != ColorAttribute::Default
                    && let Some(mut color) = opt.theme.resolve(cluster.attrs.underline_color())
                {
                    color.a = 1.0;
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
                    if let Some(i) = find_matching_font(ch, weight, style, opt) {
                        log::trace!(
                            "character {ch:>8?} with weight={weight:>8?} style={style:>8?}: requires font #{i:02}"
                        );
                        if used_font_faces.insert(i) {
                            log::debug!(
                                "using font face #{i:02} because it is required at least by character {ch:?} with weight={weight:?} style={style:?}",
                            );
                        }
                        if !opt.font.faces[i].metrics_match {
                            text_length_needed = true;
                        }
                    } else {
                        unresolved.insert(ch);
                        text_length_needed = true;
                    }
                }

                if text_length_needed {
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

    for ch in unresolved {
        log::warn!("font not found for character {ch:2} ({ch:?})");
    }

    let content = container()
        .set("x", format!("{}", pad.left))
        .set("y", format!("{}", pad.top))
        .set("fill", palette.fg(ColorAttribute::Default))
        .add(group);

    let width = (size_p.0 + pad.left + pad.right).r2p(fp);
    let height = (size_p.1 + pad.top + pad.bottom).r2p(fp);

    let font_family_list = xml_text(&opt.font.family.join(", "), "font family", "").into_owned();

    let palette = match class {
        Some(class) => palette.template(&format!("{class} .{TERMINAL_CLASS}")),
        None => palette.template(TERMINAL_CLASS),
    };
    let style = if palette.vars.is_empty() {
        String::new()
    } else {
        palette.render()?
    };

    Ok(Layers {
        style,
        font_faces: used_font_faces,
        screen: Screen {
            size: (width, height),
            font_size: opt.font.size.r2p(fp),
            font_family: font_family_list,
            background,
            content,
        },
    })
}
/// Builds an SVG path string from a contour, mapping grid coordinates with `fx` and `fy`.
fn build_svg_path(
    d: &mut String,
    contour: &[(i32, i32)],
    fx: impl Fn(i32) -> f32,
    fy: impl Fn(i32) -> f32,
) {
    let mut prev = None;
    for &(x, y) in contour {
        match prev {
            Some((px, py)) => {
                if x == px {
                    d.push_str(&format!("V{} ", fy(y)));
                } else if y == py {
                    d.push_str(&format!("H{} ", fx(x)));
                } else {
                    d.push_str(&format!("{},{} ", fx(x), fy(y),));
                }
            }
            None => {
                d.push_str(&format!("M{},{} ", fx(x), fy(y)));
            }
        }
        prev = Some((x, y));
    }
    d.push('Z');
}

/// Builds a group of shapes for the block elements and box-drawing characters on the surface.
///
/// The characters are drawn as shapes on a grid that subdivides every cell at all edges used by
/// the shapes, so that shapes of the same style in adjacent cells merge into a single outline
/// without seams. Returns `None` if there are no such characters.
///
/// Translucent shapes, such as shades, must not overlap, because overlapping parts would be
/// painted twice and show up as darker seams. So shapes of the same color are drawn as nested
/// layers instead: the first layer covers all cells of the color, every next layer covers only
/// the cells of the next higher opacity and adds just enough opacity to reach it. A boundary
/// between two opacities is then an inner part of every layer below it. The opacity of a layer
/// is applied to all of its shapes as a whole, so that their overlaps are not painted twice.
fn build_glyph_group(
    lines: &[Cow<'_, Line>],
    cols: usize,
    cell: glyphs::Cell,
    opt: &PaintOptions,
    mut style: impl FnMut(&CellAttributes) -> (ColorStyle, f32),
) -> Option<element::Group> {
    if !opt.drawing.builtin_glyphs {
        return None;
    }

    let fp = opt.drawing.precision;

    // Distinct colors and, for each color, its distinct opacities in ascending order.
    let mut colors: Vec<(ColorStyle, Vec<f32>)> = Vec::new();
    let mut items = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        for cell_ref in line.visible_cells() {
            let Some(glyph) = cell_ref
                .str()
                .chars()
                .next()
                .and_then(|ch| glyphs::glyph(ch, cell))
            else {
                continue;
            };

            let (color, opacity) = style(cell_ref.attrs());
            let opacity = (opacity * glyph.opacity).r2p(fp);
            let key = match colors.iter().position(|c| c.0 == color) {
                Some(key) => key,
                None => {
                    colors.push((color, Vec::new()));
                    colors.len() - 1
                }
            };
            colors[key].1.push(opacity);
            items.push((cell_ref.cell_index(), row, glyph, key, opacity));
        }
    }

    if items.is_empty() {
        return None;
    }

    for (_, levels) in &mut colors {
        levels.sort_by(f32::total_cmp);
        levels.dedup();
    }
    let items: Vec<_> = items
        .into_iter()
        .map(|(col, row, glyph, key, opacity)| {
            let level = colors[key].1.partition_point(|&o| o < opacity);
            (col, row, glyph, key, level)
        })
        .collect();
    let depth = colors.iter().map(|c| c.1.len()).max().unwrap_or_default();

    // Edges of the subdivided cell, snapped to the output precision so that equal edges
    // computed in different ways fall on the same grid line.
    let snap = |v: f32| v.r2p(fp);
    let mut xs = vec![0.0, cell.width];
    let mut ys = vec![0.0, cell.height];
    for rect in items.iter().flat_map(|item| &item.2.rects) {
        xs.extend([snap(rect.x0), snap(rect.x1)]);
        ys.extend([snap(rect.y0), snap(rect.y1)]);
    }
    for edges in [&mut xs, &mut ys] {
        edges.sort_by(f32::total_cmp);
        edges.dedup();
    }
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);

    let grid_cols = cols * nx;
    let grid_rows = lines.len() * ny;
    let mut grid = vec![None; grid_cols * grid_rows];
    for (col, row, glyph, key, level) in &items {
        for rect in &glyph.rects {
            let x_range = xs.partition_point(|&x| x < snap(rect.x0))
                ..xs.partition_point(|&x| x < snap(rect.x1));
            let y_range = ys.partition_point(|&y| y < snap(rect.y0))
                ..ys.partition_point(|&y| y < snap(rect.y1));
            for y in y_range.clone() {
                let offset = (row * ny + y) * grid_cols + col * nx;
                grid[offset + x_range.start..offset + x_range.end].fill(Some((*key, *level)));
            }
        }
    }

    let fx = |x: i32| (((x as usize / nx) as f32) * cell.width + xs[x as usize % nx]).r2p(fp);
    let fy = |y: i32| (((y as usize / ny) as f32) * cell.height + ys[y as usize % ny]).r2p(fp);

    // Paths of each layer, indexed by color.
    let mut layers = Vec::with_capacity(depth);
    for layer in 0..depth {
        let mut rects = vec![String::new(); colors.len()];
        let mut polygons = vec![String::new(); colors.len()];
        let mut curves = vec![String::new(); colors.len()];

        let shapes = tracing::trace(grid_cols, grid_rows, |x, y| {
            grid[y * grid_cols + x].and_then(|(key, level)| (level >= layer).then_some(key))
        });
        for shape in shapes {
            let d = &mut rects[shape.key];
            for contour in &shape.path {
                if !d.is_empty() {
                    d.push(' ');
                }
                build_svg_path(d, contour, fx, fy);
            }
        }

        for (col, row, glyph, key, _) in items.iter().filter(|item| item.4 >= layer) {
            let x = |v: f32| (*col as f32 * cell.width + v).r2p(fp);
            let y = |v: f32| (*row as f32 * cell.height + v).r2p(fp);

            // Polygons of the same color are combined into a single path, so that polygons in
            // adjacent cells are rasterized together and join without seams.
            let d = &mut polygons[*key];
            for polygon in &glyph.polygons {
                for (i, &(px, py)) in polygon.iter().enumerate() {
                    if !d.is_empty() {
                        d.push(' ');
                    }
                    d.push_str(&format!(
                        "{}{},{}",
                        if i == 0 { "M" } else { "L" },
                        x(px),
                        y(py)
                    ));
                }
                d.push_str(" Z");
            }

            // Curves of the same color are combined into a single path.
            let d = &mut curves[*key];
            for curve in &glyph.curves {
                if !d.is_empty() {
                    d.push(' ');
                }
                d.push_str(&format!("M{},{}", x(curve.start.0), y(curve.start.1)));
                for segment in &curve.segments {
                    match *segment {
                        glyphs::Segment::Line((px, py)) => {
                            d.push_str(&format!(" L{},{}", x(px), y(py)));
                        }
                        glyphs::Segment::Arc {
                            to: (px, py),
                            radius,
                            clockwise,
                        } => {
                            let r = radius.r2p(fp);
                            let sweep = u8::from(clockwise);
                            d.push_str(&format!(" A{r},{r} 0 0 {sweep} {},{}", x(px), y(py)));
                        }
                    }
                }
            }
        }

        layers.push((rects, polygons, curves));
    }

    let mut group = element::Group::new();
    let stroke = opt.drawing.stroke;
    if let Some(stroke) = stroke {
        group = group.set("stroke-width", stroke.r2p(fp));
    }

    for (key, (color, levels)) in colors.iter().enumerate() {
        let mut below = 0.0;
        for (layer, &level) in levels.iter().enumerate() {
            // Opacity that brings the layers below up to the opacity of this layer.
            let opacity = ((level - below) / (1.0 - below)).r2p(fp);
            below = level;

            // Filled shapes are widened by the extra stroke, so curves are widened by the same amount.
            let curve_width = (glyphs::LIGHT + stroke.map(|s| s.f32()).unwrap_or_default()).r2p(fp);

            let (rects, polygons, curves) = &layers[layer];
            let mut paths = Vec::new();
            for d in [&rects[key], &polygons[key]] {
                if d.is_empty() {
                    continue;
                }
                let mut path = element::Path::new()
                    .set("fill", color.clone())
                    .set("d", d.clone());
                if stroke.is_some() {
                    path = path.set("stroke", color.clone());
                }
                paths.push(path);
            }
            if !curves[key].is_empty() {
                paths.push(
                    element::Path::new()
                        .set("fill", "none")
                        .set("stroke", color.clone())
                        .set("stroke-width", curve_width)
                        .set("d", curves[key].clone()),
                );
            }

            match (opacity < 1.0, paths.len()) {
                (false, _) => {
                    for path in paths {
                        group = group.add(path);
                    }
                }
                (true, 1) => group = group.add(paths.remove(0).set("opacity", opacity)),
                (true, _) => {
                    // The paths overlap where they join, so the opacity is applied to them as a whole.
                    let mut layer = element::Group::new().set("opacity", opacity);
                    for path in paths {
                        layer = layer.add(path);
                    }
                    group = group.add(layer);
                }
            }
        }
    }

    Some(group)
}

fn subdivide<'a>(
    line: &'a Line,
    cluster: &'a CellCluster,
    opt: &'a PaintOptions,
) -> Subclusters<'a> {
    let (weight, style) = font_params(&cluster.attrs, opt);

    Subclusters {
        line,
        cluster,
        opt,
        chars: cluster.text.char_indices(),
        cell_range: cluster.first_cell_idx..cluster.first_cell_idx,
        text_range: 0..0,
        weight,
        style,
        next: None,
        font: None,
    }
}

/// An iterator for iterating over subclusters of a cell cluster.
struct Subclusters<'a> {
    line: &'a Line,
    cluster: &'a CellCluster,
    opt: &'a PaintOptions,
    chars: std::str::CharIndices<'a>,
    cell_range: Range<usize>,
    text_range: Range<usize>,
    weight: FontWeight,
    style: FontStyle,
    next: Option<CellRef<'a>>,
    font: Option<usize>,
}

impl<'a> Subclusters<'a> {
    /// Splits the current subcluster and returns the text and cell range.
    ///
    /// # Returns
    ///
    /// An `Option` containing a tuple with the text and cell range of the subcluster.
    fn split(&mut self) -> Option<(&'a str, Range<usize>)> {
        if self.text_range.is_empty() {
            return None;
        }

        let segment = (
            &self.cluster.text[self.text_range.clone()],
            self.cell_range.clone(),
        );
        self.text_range.start = self.text_range.end;
        self.cell_range.start = self.cell_range.end;
        Some(segment)
    }

    /// Retrieves the next cell in the line.
    ///
    /// # Returns
    ///
    /// An `Option` containing a reference to the next cell.
    fn next_cell(&mut self) -> Option<CellRef<'a>> {
        let (i, _) = self.chars.next()?;
        let initial_idx = self.cluster.byte_to_cell_idx(i);

        // Skip consecutive indices that map to the same cell
        while self
            .chars
            .clone()
            .next()
            .map(|(i, _)| self.cluster.byte_to_cell_idx(i) == initial_idx)
            .unwrap_or(false)
        {
            self.chars.next();
        }

        self.line.get_cell(initial_idx)
    }
}
impl<'a> Iterator for Subclusters<'a> {
    type Item = (&'a str, Range<usize>);

    /// Advances the iterator and returns the next subcluster.
    ///
    /// Returns `None` when iteration is finished.
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if self.next.is_none() {
                self.next = self.next_cell();
            }

            let Some(next) = self.next else {
                return self.split();
            };

            let ch = next.str().chars().next();

            // Characters drawn as shapes are left out of the text.
            if self.opt.drawing.builtin_glyphs && ch.is_some_and(glyphs::is_builtin) {
                if let Some(segment) = self.split() {
                    return Some(segment);
                }
                self.cell_range.end += next.width();
                self.cell_range.start = self.cell_range.end;
                self.text_range.end += next.str().len();
                self.text_range.start = self.text_range.end;
                self.next = None;
                continue;
            }

            let font = ch.and_then(|ch| find_matching_font(ch, self.weight, self.style, self.opt));
            let old_font = std::mem::replace(&mut self.font, font);

            let old_mm = old_font
                .map(|i| self.opt.font.faces[i].metrics_match)
                .unwrap_or_default();

            let new_mm = self
                .font
                .map(|i| self.opt.font.faces[i].metrics_match)
                .unwrap_or_default();

            let split = next.width() > 1 || (old_font != self.font && !(old_mm && new_mm));

            log::trace!(
                "char={ch:?} old-font={old_font:?} new-font={new_font:?} old-mm={old_mm} new-mm={new_mm} width={width} split={split}",
                new_font = self.font,
                width = next.width(),
            );

            if split && let Some(segment) = self.split() {
                return Some(segment);
            }

            self.cell_range.end += next.width();
            self.text_range.end += next.str().len();
            self.next = None;

            if next.width() > 1 {
                return self.split();
            }
        }
    }
}

// ---

struct PaletteBuilder {
    bg: Color,
    fg: Color,
    theme: Rc<Theme>,
    has_bg: bool,
    has_fg: bool,
    has_br_fg: bool,
    palette: BTreeMap<u8, Color>,
    var_palette: bool,
}

impl PaletteBuilder {
    /// Creates a new `PaletteBuilder`.
    ///
    /// # Arguments
    ///
    /// * `bg` - The background color.
    /// * `fg` - The foreground color.
    /// * `theme` - The theme to use.
    /// * `var_palette` - Whether to use a variable palette.
    fn new(bg: Color, fg: Color, theme: Rc<Theme>, var_palette: bool) -> Self {
        Self {
            bg,
            fg,
            theme,
            has_bg: false,
            has_fg: false,
            has_br_fg: false,
            palette: BTreeMap::new(),
            var_palette,
        }
    }

    /// Resolves the background color style and adds it to the palette.
    ///
    /// # Arguments
    ///
    /// * `attr` - The color attribute.
    ///
    /// # Returns
    ///
    /// The resolved background color style.
    fn bg(&mut self, attr: ColorAttribute) -> ColorStyle {
        match attr {
            ColorAttribute::Default => {
                if !self.var_palette {
                    return ColorStyle::Custom(self.bg);
                }
                self.has_bg = true;
                ColorStyleId::DefaultBackground.into()
            }
            ColorAttribute::PaletteIndex(i) => {
                let bg = self.bg;
                let color = || self.theme.resolve(attr).unwrap_or(bg);
                if !self.var_palette {
                    return ColorStyle::Custom(color());
                }
                self.palette.entry(i).or_insert_with(color);
                ColorStyleId::Palette(i).into()
            }
            ColorAttribute::TrueColorWithDefaultFallback(c)
            | ColorAttribute::TrueColorWithPaletteFallback(c, _) => Self::custom(c),
        }
    }

    /// Resolves the foreground color style and adds it to the palette.
    ///
    /// # Arguments
    ///
    /// * `attr` - The color attribute.
    ///
    /// # Returns
    ///
    /// The resolved foreground color style.
    fn fg(&mut self, attr: ColorAttribute) -> ColorStyle {
        match attr {
            ColorAttribute::Default => {
                if !self.var_palette {
                    return ColorStyle::Custom(self.fg);
                }
                self.has_fg = true;
                ColorStyleId::DefaultForeground.into()
            }
            ColorAttribute::PaletteIndex(i) => {
                let fg = self.fg;
                let color = || self.theme.resolve(attr).unwrap_or(fg);
                if !self.var_palette {
                    return ColorStyle::Custom(color());
                }
                self.palette.entry(i).or_insert_with(color);
                ColorStyleId::Palette(i).into()
            }
            ColorAttribute::TrueColorWithDefaultFallback(c)
            | ColorAttribute::TrueColorWithPaletteFallback(c, _) => Self::custom(c),
        }
    }

    /// Resolves the bright foreground color style and adds it to the palette.
    ///
    /// # Arguments
    ///
    /// * `attr` - The color attribute.
    ///
    /// # Returns
    ///
    /// The resolved bright foreground color style.
    fn bright_fg(&mut self, attr: ColorAttribute) -> ColorStyle {
        let attr = match attr {
            ColorAttribute::Default => {
                if !self.var_palette {
                    return ColorStyle::Custom(*self.theme.bright_fg.as_ref().unwrap_or(&self.fg));
                }
                self.has_br_fg = true;
                return ColorStyleId::BrightForeground.into();
            }
            ColorAttribute::PaletteIndex(i) if i < 8 => ColorAttribute::PaletteIndex(i + 8),
            _ => attr,
        };
        self.fg(attr)
    }

    /// Generates a CSS template for the theme containing built palette colors.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the theme.
    ///
    /// # Returns
    ///
    /// The generated CSS template.
    fn template(&self, name: &str) -> PaletteStyle {
        let mut vars = Vec::new();
        if self.has_bg {
            vars.push((
                ColorStyleId::DefaultBackground.name().into(),
                self.bg.to_css_hex().to_string(),
            ));
        }
        if self.has_fg {
            vars.push((
                ColorStyleId::DefaultForeground.name().into(),
                self.fg.to_css_hex().to_string(),
            ));
        }
        if self.has_br_fg {
            vars.push((
                ColorStyleId::BrightForeground.name().into(),
                self.theme
                    .bright_fg
                    .as_ref()
                    .unwrap_or(&self.fg)
                    .to_css_hex()
                    .to_string(),
            ));
        }
        for (i, color) in &self.palette {
            vars.push((
                ColorStyleId::Palette(*i).name().into(),
                color.to_css_hex().to_string(),
            ));
        }

        PaletteStyle {
            name: name.into(),
            vars,
        }
    }

    /// Creates a custom color style.
    ///
    /// # Arguments
    ///
    /// * `c` - The color tuple.
    ///
    /// # Returns
    ///
    /// The custom color style.
    fn custom(c: SrgbaTuple) -> ColorStyle {
        ColorStyle::Custom(Color::new(c.0, c.1, c.2, c.3))
    }
}

// ---

#[derive(Debug, Clone, PartialEq)]
enum ColorStyle {
    Themed(ColorStyleId),
    Custom(Color),
}

impl ColorStyle {
    /// Renders the color style as a string.
    ///
    /// # Returns
    ///
    /// The rendered color style.
    fn render(&self) -> Cow<'static, str> {
        match self {
            ColorStyle::Themed(id) => format!("var({id})").into(),
            ColorStyle::Custom(color) => color.to_css_hex().to_string().into(),
        }
    }
}

impl PartialEq<ColorStyleId> for ColorStyle {
    fn eq(&self, id: &ColorStyleId) -> bool {
        match self {
            ColorStyle::Themed(i) => i == id,
            _ => false,
        }
    }
}

impl std::fmt::Display for ColorStyle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.render())
    }
}

impl From<ColorStyle> for svg::node::Value {
    fn from(style: ColorStyle) -> Self {
        style.render().as_ref().into()
    }
}

impl From<ColorStyleId> for ColorStyle {
    fn from(id: ColorStyleId) -> Self {
        ColorStyle::Themed(id)
    }
}

// ---

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColorStyleId {
    DefaultBackground,
    DefaultForeground,
    BrightForeground,
    Palette(u8),
}

impl ColorStyleId {
    /// Returns the name of the color style ID.
    ///
    /// # Returns
    ///
    /// The name of the color style ID.
    fn name(&self) -> Cow<'static, str> {
        match self {
            ColorStyleId::DefaultBackground => "--bg".into(),
            ColorStyleId::DefaultForeground => "--fg".into(),
            ColorStyleId::BrightForeground => "--br-fg".into(),
            ColorStyleId::Palette(i) => format!("--c-{i}").into(),
        }
    }
}

impl std::fmt::Display for ColorStyleId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.name())
    }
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

#[derive(Template)]
#[template(path = "styles/theme.css")]
struct PaletteStyle {
    name: String,
    vars: Vec<(String, String)>,
}

#[cfg(test)]
mod tests;
