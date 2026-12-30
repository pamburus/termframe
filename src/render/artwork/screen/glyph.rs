use crate::font::FontMatcher;
use std::ops::Range;

use svgkit::node::element;
use termwiz::{cell::CellAttributes, cellcluster::CellCluster, surface::line::CellRef};

use super::{
    super::{font::font_params, resources::RoundToPrecision},
    IndexedLine,
    palette::ColorStyle,
};
use crate::render::{DrawingOptions, FontOptions, FontStyle, FontWeight, glyphs, tracing};

/// Builds an SVG path string from a contour, mapping grid coordinates with `fx` and `fy`.
pub(super) fn build_svg_path(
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

/// Builds a group of shapes for the built-in glyphs on the surface.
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
pub(super) fn build_glyph_group(
    lines: &[IndexedLine<'_>],
    cols: usize,
    cell: glyphs::Cell,
    drawing: &DrawingOptions,
    mut style: impl FnMut(&CellAttributes) -> (ColorStyle, f32),
) -> Option<element::Group> {
    if !drawing.builtin_glyphs {
        return None;
    }

    let fp = drawing.precision;

    // Distinct colors and, for each color, its distinct opacities in ascending order.
    let mut colors: Vec<(ColorStyle, Vec<f32>)> = Vec::new();
    let mut items = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        for cell_ref in line.cells.iter().flatten() {
            let Some(glyph) =
                glyphs::builtin_char(cell_ref.str()).and_then(|ch| glyphs::glyph(ch, cell))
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
            items.push((
                cell_ref.cell_index(),
                row,
                glyph,
                key,
                opacity,
                cell_ref.width(),
            ));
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
        .map(|(col, row, glyph, key, opacity, width)| {
            let level = colors[key].1.partition_point(|&o| o < opacity);
            (col, row, glyph, key, level, width)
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
    for (col, row, glyph, key, level, _) in &items {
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
        let mut outlines = vec![Vec::new(); colors.len()];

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

        for (col, row, glyph, key, _, width) in items.iter().filter(|item| item.4 >= layer) {
            let x = |v: f32| (*col as f32 * cell.width + v).r2p(fp);
            let y = |v: f32| (*row as f32 * cell.height + v).r2p(fp);

            if let Some(outline) = glyph.outline {
                let width = cell.width * *width as f32;
                let outline_width = f32::from(outline.width);
                let outline_height = f32::from(outline.height);
                let scale = outline.scale_to_fit(width, cell.height);
                let left = x((width - outline_width * scale) / 2.0);
                let top = y((cell.height - outline_height * scale) / 2.0);
                let color = &colors[*key].0;
                let mut path = element::Path::new()
                    .set("fill", color.clone())
                    .set("d", outline.path)
                    .set(
                        "transform",
                        format!("translate({left},{top}) scale({scale})"),
                    );
                if let Some(stroke) = drawing.stroke {
                    path = path
                        .set("stroke", color.clone())
                        .set("stroke-width", (stroke.f32() / scale).r2p(fp));
                }
                outlines[*key].push(path);
            }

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

        layers.push((rects, polygons, curves, outlines));
    }

    let mut group = element::Group::new();
    let stroke = drawing.stroke;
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

            let (rects, polygons, curves, outlines) = &layers[layer];
            let mut paths = outlines[key].clone();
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

pub(super) fn subdivide<'a>(
    line: &'a IndexedLine<'a>,
    cluster: &'a CellCluster,
    font_options: &'a FontOptions,
    builtin_glyphs: bool,
    match_font: FontMatcher,
) -> Subclusters<'a> {
    let (weight, style) = font_params(&cluster.attrs, font_options);

    Subclusters {
        line,
        cluster,
        font_options,
        builtin_glyphs,
        match_font,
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
pub(super) struct Subclusters<'a> {
    line: &'a IndexedLine<'a>,
    cluster: &'a CellCluster,
    font_options: &'a FontOptions,
    builtin_glyphs: bool,
    match_font: FontMatcher,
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
    fn split(&mut self, mixed_face: bool) -> Option<Subcluster<'a>> {
        if self.text_range.is_empty() {
            return None;
        }

        let segment = Subcluster {
            text: &self.cluster.text[self.text_range.clone()],
            range: self.cell_range.clone(),
            mixed_face,
        };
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

pub(super) struct Subcluster<'a> {
    pub text: &'a str,
    pub range: Range<usize>,
    pub mixed_face: bool,
}

impl<'a> Iterator for Subclusters<'a> {
    type Item = Subcluster<'a>;

    /// Advances the iterator and returns the next subcluster.
    ///
    /// Returns `None` when iteration is finished.
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if self.next.is_none() {
                self.next = self.next_cell();
            }

            let Some(next) = self.next else {
                return self.split(false);
            };

            // Characters drawn as shapes are left out of the text.
            if self.builtin_glyphs && glyphs::builtin_char(next.str()).is_some() {
                if let Some(segment) = self.split(false) {
                    return Some(segment);
                }
                self.cell_range.end += next.width();
                self.cell_range.start = self.cell_range.end;
                self.text_range.end += next.str().len();
                self.text_range.start = self.text_range.end;
                self.next = None;
                continue;
            }

            let mut chars = next.str().chars();
            let ch = chars.next();
            let face = |ch| (self.match_font)(ch, self.weight, self.style, self.font_options);
            let font = ch.and_then(face);
            // A fallback for the whole cell can have different advances even
            // when the individual characters match the grid in separate faces.
            let mixed_face = next.width() == 1 && chars.any(|ch| face(ch) != font);
            let isolate = next.width() > 1 || mixed_face;
            let old_font = std::mem::replace(&mut self.font, font);

            let old_mm = old_font
                .map(|i| self.font_options.faces[i].metrics_match)
                .unwrap_or_default();

            let new_mm = self
                .font
                .map(|i| self.font_options.faces[i].metrics_match)
                .unwrap_or_default();

            let split = isolate || (old_font != self.font && !(old_mm && new_mm));

            log::trace!(
                "char={ch:?} old-font={old_font:?} new-font={new_font:?} old-mm={old_mm} new-mm={new_mm} width={width} split={split}",
                new_font = self.font,
                width = next.width(),
            );

            if split && let Some(segment) = self.split(false) {
                return Some(segment);
            }

            self.cell_range.end += next.width();
            self.text_range.end += next.str().len();
            self.next = None;

            if isolate {
                return self.split(mixed_face);
            }
        }
    }
}

#[cfg(test)]
mod tests;
