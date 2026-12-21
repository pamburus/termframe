//! Raster paint order, viewports, clipping, and the effects used by still artwork.

use std::collections::HashMap;

use anyhow::{Context, bail};
use svgkit::Node;
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, Mask, MaskType, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, Point, RadialGradient, Rect, SpreadMode, Stroke, Transform,
};

use super::{
    path::{attribute, length, number, shape, transform},
    text::Fonts,
};

pub(super) fn draw(
    pixmap: &mut Pixmap,
    root: &dyn Node,
    terminal: &dyn Node,
    size: (f32, f32),
    scale: f32,
    fonts: Fonts<'_>,
    title_families: &[String],
) -> anyhow::Result<()> {
    let mut definitions = HashMap::new();
    collect_definitions(root, &mut definitions)?;
    let painter = Painter {
        definitions,
        fonts,
        terminal,
        unframed: std::ptr::addr_eq(root, terminal),
    };
    let style = Style {
        viewport: size,
        font_families: Some(title_families),
        transform: Transform::from_scale(scale, scale),
        ..Style::default()
    };
    painter.node(pixmap, root, style)
}

fn collect_definitions<'a>(
    node: &'a dyn Node,
    definitions: &mut HashMap<&'a str, &'a dyn Node>,
) -> anyhow::Result<()> {
    if node.get_name() == "style" {
        bail!("unsupported still artwork element style");
    }
    if let Some(id) = attribute(node, "id") {
        definitions.insert(id, node);
    }
    if let Some(children) = node.get_children() {
        for child in children {
            collect_definitions(child.as_ref(), definitions)?;
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) struct Style<'a> {
    pub transform: Transform,
    pub viewport: (f32, f32),
    pub font_size: f32,
    pub font_families: Option<&'a [String]>,
    pub weight: u16,
    pub italic: bool,
    pub fill: Option<Brush<'a>>,
    stroke: Option<Brush<'a>>,
    stroke_width: f32,
    line_cap: LineCap,
    pub(super) fill_opacity: f32,
    stroke_opacity: f32,
    pub opacity: f32,
}

impl Default for Style<'_> {
    fn default() -> Self {
        Self {
            transform: Transform::identity(),
            viewport: (0.0, 0.0),
            font_size: 16.0,
            font_families: None,
            weight: 400,
            italic: false,
            fill: Some(Brush::Solid(Color::BLACK)),
            stroke: None,
            stroke_width: 1.0,
            line_cap: LineCap::Butt,
            fill_opacity: 1.0,
            stroke_opacity: 1.0,
            opacity: 1.0,
        }
    }
}

impl<'a> Style<'a> {
    pub(super) fn inherit(mut self, node: &'a dyn Node) -> anyhow::Result<Self> {
        self.transform = self.transform.pre_concat(transform(node)?);
        self.font_size = length(
            node,
            "font-size",
            self.font_size,
            self.font_size,
            self.font_size,
        );
        if let Some(weight) = attribute(node, "font-weight") {
            self.weight = match weight {
                "bold" => 700,
                "normal" => 400,
                "bolder" if self.weight < 350 => 400,
                "bolder" if self.weight < 550 => 700,
                "bolder" => self.weight.max(900),
                "lighter" if self.weight < 550 => self.weight.min(100),
                "lighter" if self.weight < 750 => 400,
                "lighter" => 700,
                value => value.parse().unwrap_or(self.weight),
            };
        }
        if let Some(style) = attribute(node, "font-style") {
            self.italic = matches!(style, "italic" | "oblique");
        }
        if let Some(fill) = attribute(node, "fill") {
            self.fill = Brush::parse(fill)?;
        }
        if let Some(stroke) = attribute(node, "stroke") {
            self.stroke = Brush::parse(stroke)?;
        }
        self.stroke_width = number(node, "stroke-width", self.stroke_width);
        self.fill_opacity = number(node, "fill-opacity", self.fill_opacity);
        self.stroke_opacity = number(node, "stroke-opacity", self.stroke_opacity);
        self.opacity *= number(node, "opacity", 1.0);
        self.line_cap = match attribute(node, "stroke-linecap") {
            Some("round") => LineCap::Round,
            Some("square") => LineCap::Square,
            Some("butt") => LineCap::Butt,
            _ => self.line_cap,
        };
        Ok(self)
    }

    fn length(self, node: &dyn Node, name: &str, axis: f32, default: f32) -> f32 {
        length(node, name, self.font_size, axis, default)
    }

    pub(super) fn text_paint(self) -> anyhow::Result<Option<Paint<'static>>> {
        match self.fill {
            Some(Brush::Solid(color)) => Ok(Some(paint(color, self.opacity * self.fill_opacity))),
            Some(Brush::Reference(_)) => bail!("unsupported gradient on text"),
            None => Ok(None),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Brush<'a> {
    Solid(Color),
    Reference(&'a str),
}

impl<'a> Brush<'a> {
    fn parse(value: &'a str) -> anyhow::Result<Option<Self>> {
        if value.starts_with("url(") {
            Ok(Some(Self::Reference(value)))
        } else {
            Ok(color(value)?.map(Self::Solid))
        }
    }
}

pub(super) fn color(value: &str) -> anyhow::Result<Option<Color>> {
    if value == "none" {
        return Ok(None);
    }
    let value: csscolorparser::Color = value
        .parse()
        .with_context(|| format!("invalid still artwork color {value:?}"))?;
    let [r, g, b, a] = value.to_rgba8();
    Ok(Some(Color::from_rgba8(r, g, b, a)))
}

fn paint(mut color: Color, opacity: f32) -> Paint<'static> {
    color.set_alpha((color.alpha() * opacity).clamp(0.0, 1.0));
    let mut paint = Paint::default();
    paint.set_color(color);
    paint
}

/// Composite overlapping paints as a single translucent object.
pub(super) fn with_opacity(
    target: &mut Pixmap,
    opacity: f32,
    draw: impl FnOnce(&mut Pixmap) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    if opacity >= 1.0 {
        return draw(target);
    }
    let mut layer = Pixmap::new(target.width(), target.height())
        .context("could not allocate artwork opacity layer")?;
    draw(&mut layer)?;
    let paint = PixmapPaint {
        opacity,
        ..PixmapPaint::default()
    };
    target.draw_pixmap(0, 0, layer.as_ref(), &paint, Transform::identity(), None);
    Ok(())
}

struct Painter<'a> {
    definitions: HashMap<&'a str, &'a dyn Node>,
    fonts: Fonts<'a>,
    terminal: &'a dyn Node,
    unframed: bool,
}

impl<'a> Painter<'a> {
    fn node(
        &self,
        pixmap: &mut Pixmap,
        node: &'a dyn Node,
        inherited: Style<'a>,
    ) -> anyhow::Result<()> {
        let mut style = inherited.inherit(node)?;
        if std::ptr::addr_eq(node, self.terminal) {
            style.font_families = None;
        }
        if style.opacity < 1.0 && matches!(node.get_name(), "g" | "svg" | "text") {
            let opacity = style.opacity;
            style.opacity = 1.0;
            return with_opacity(pixmap, opacity, |layer| self.paint_node(layer, node, style));
        }
        self.paint_node(pixmap, node, style)
    }

    fn paint_node(
        &self,
        pixmap: &mut Pixmap,
        node: &'a dyn Node,
        style: Style<'a>,
    ) -> anyhow::Result<()> {
        if let Some(clip) = self.reference(node, "clip-path")? {
            let geometry = clip
                .get_children()
                .and_then(|children| children.first())
                .context("empty artwork clip")?;
            if let Some(path) = shape(geometry.as_ref(), style.font_size, style.viewport)? {
                return self.clipped(pixmap, &path, style, |layer, style| {
                    self.content(layer, node, style)
                });
            }
            return Ok(());
        }
        self.content(pixmap, node, style)
    }

    fn content(
        &self,
        pixmap: &mut Pixmap,
        node: &'a dyn Node,
        style: Style<'a>,
    ) -> anyhow::Result<()> {
        let name = node.get_name();
        // Filters and masks are currently implemented for paths and basic
        // shapes. Reject other attachments here before they can be ignored.
        if !matches!(name, "rect" | "circle" | "ellipse" | "line" | "path")
            && (attribute(node, "filter").is_some() || attribute(node, "mask").is_some())
        {
            bail!("unsupported PNG filter or mask on {name}");
        }
        match name {
            "svg" => self.viewport(pixmap, node, style),
            "g" => self.children(pixmap, node, style),
            "defs" | "radialGradient" | "clipPath" | "filter" | "mask" => Ok(()),
            "text" => self.fonts.draw(pixmap, node, style),
            "rect" | "circle" | "ellipse" | "line" | "path" => {
                if let Some(path) = shape(node, style.font_size, style.viewport)? {
                    let filter = self.reference(node, "filter")?;
                    let mask = self.reference(node, "mask")?;
                    let overlapping_paints = style.fill.is_some()
                        && style.stroke.is_some()
                        && style.stroke_width > 0.0
                        && path.bounds().width() > 0.0
                        && path.bounds().height() > 0.0;
                    if filter.is_some()
                        || mask.is_some()
                        || (style.opacity < 1.0 && overlapping_paints)
                    {
                        self.shape_layer(pixmap, &path, style, filter, mask)
                    } else {
                        self.draw_path(pixmap, &path, style)
                    }
                } else {
                    Ok(())
                }
            }
            name => bail!("unsupported still artwork element {name}"),
        }
    }

    fn children(
        &self,
        pixmap: &mut Pixmap,
        node: &'a dyn Node,
        style: Style<'a>,
    ) -> anyhow::Result<()> {
        for child in node.get_children().into_iter().flatten() {
            self.node(pixmap, child.as_ref(), style)?;
        }
        Ok(())
    }

    fn viewport(
        &self,
        pixmap: &mut Pixmap,
        node: &'a dyn Node,
        mut style: Style<'a>,
    ) -> anyhow::Result<()> {
        let (w, h) = style.viewport;
        let x = style.length(node, "x", w, 0.0);
        let y = style.length(node, "y", h, 0.0);
        let width = style.length(node, "width", w, w);
        let height = style.length(node, "height", h, h);
        if width <= 0.0 || height <= 0.0 {
            return Ok(());
        }
        style.viewport = if self.unframed && std::ptr::addr_eq(node, self.terminal) {
            // The windowless screen's percentage background covers the full bitmap.
            let (sx, sy) = style.transform.get_scale();
            (pixmap.width() as f32 / sx, pixmap.height() as f32 / sy)
        } else {
            (width, height)
        };
        style.transform = style.transform.pre_translate(x, y);
        let paint_children = |pixmap: &mut Pixmap, mut style: Style<'a>| {
            if let Some(view_box) = attribute(node, "viewBox") {
                let svgtypes::ViewBox { x, y, w, h } = view_box.parse()?;
                let scale = (width / w as f32).min(height / h as f32);
                let dx = (width - w as f32 * scale) / 2.0;
                let dy = (height - h as f32 * scale) / 2.0;
                style.transform = style
                    .transform
                    .pre_translate(dx, dy)
                    .pre_scale(scale, scale)
                    .pre_translate(-x as f32, -y as f32);
                style.viewport = (w as f32, h as f32);
            }
            self.children(pixmap, node, style)
        };
        if attribute(node, "overflow") == Some("hidden") {
            let rect =
                Rect::from_xywh(0.0, 0.0, width, height).context("invalid artwork viewport")?;
            self.clipped(pixmap, &PathBuilder::from_rect(rect), style, paint_children)
        } else {
            paint_children(pixmap, style)
        }
    }

    fn reference(&self, node: &dyn Node, attr: &str) -> anyhow::Result<Option<&'a dyn Node>> {
        let Some(value) = attribute(node, attr) else {
            return Ok(None);
        };
        self.definition(value).map(Some)
    }

    fn definition(&self, value: &str) -> anyhow::Result<&'a dyn Node> {
        let id = value
            .strip_prefix("url(#")
            .and_then(|value| value.strip_suffix(')'))
            .context("invalid artwork reference")?;
        self.definitions
            .get(id)
            .copied()
            .with_context(|| format!("missing artwork definition {id:?}"))
    }

    fn clipped(
        &self,
        pixmap: &mut Pixmap,
        path: &Path,
        style: Style<'a>,
        draw: impl FnOnce(&mut Pixmap, Style<'a>) -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        let Some(bounds) = Bounds::new(pixmap, path, style.transform, 0.0) else {
            return Ok(());
        };
        let (mut layer, style) = bounds.layer(style)?;
        draw(&mut layer, style)?;
        let mut mask =
            Mask::new(bounds.width, bounds.height).context("could not allocate artwork clip")?;
        mask.fill_path(path, FillRule::Winding, true, style.transform);
        layer.apply_mask(&mask);
        bounds.composite(pixmap, &layer, 1.0);
        Ok(())
    }

    fn shape_layer(
        &self,
        pixmap: &mut Pixmap,
        path: &Path,
        style: Style<'a>,
        filter: Option<&dyn Node>,
        mask: Option<&'a dyn Node>,
    ) -> anyhow::Result<()> {
        // Shared still artwork uses a single Gaussian blur.
        let sigma = if let Some(filter) = filter {
            let blur = filter
                .get_children()
                .filter(|children| children.len() == 1)
                .and_then(|children| children.first())
                .filter(|blur| blur.get_name() == "feGaussianBlur")
                .context("unsupported PNG artwork filter")?;
            number(blur.as_ref(), "stdDeviation", 0.0)
        } else {
            0.0
        };
        let scale = style.transform.get_scale().0;
        let sigma = (sigma * scale).max(0.0);
        let extent = style.stroke.map_or(0.0, |_| {
            let transform = style.transform;
            let scale = (transform.sx.abs() + transform.kx.abs())
                .max(transform.sy.abs() + transform.ky.abs());
            style.stroke_width * scale * Stroke::default().miter_limit / 2.0
        });
        let blur_radius = if sigma > 0.0 {
            (3.0 * sigma).ceil() + 3.0
        } else {
            0.0
        };
        let Some(bounds) = Bounds::new(
            pixmap,
            path,
            style.transform,
            blur_radius + extent.ceil() + 1.0,
        ) else {
            return Ok(());
        };
        // Include the source pixels that can contribute to the visible result,
        // even when an ancestor's clip starts inside the filter footprint.
        let bounds = bounds.with_halo(blur_radius as u32)?;
        let opacity = style.opacity;
        let (mut layer, style) = bounds.layer(Style {
            opacity: 1.0,
            ..style
        })?;
        self.draw_path(&mut layer, path, style)?;
        if sigma > 0.0 {
            blur(&mut layer, sigma);
        }
        if let Some(mask) = mask {
            let mut image = Pixmap::new(bounds.width, bounds.height)
                .context("could not allocate artwork mask")?;
            self.children(&mut image, mask, style)?;
            layer.apply_mask(&Mask::from_pixmap(image.as_ref(), MaskType::Luminance));
        }
        bounds.composite(pixmap, &layer, opacity);
        Ok(())
    }

    fn shape_paint(
        &self,
        brush: Brush<'_>,
        opacity: f32,
        bounds: Rect,
    ) -> anyhow::Result<Paint<'static>> {
        match brush {
            Brush::Solid(color) => Ok(paint(color, opacity)),
            Brush::Reference(value) => radial_paint(self.definition(value)?, opacity, bounds),
        }
    }

    fn draw_path(&self, pixmap: &mut Pixmap, path: &Path, style: Style<'_>) -> anyhow::Result<()> {
        let bounds = path.bounds();
        if let Some(fill) = style.fill
            && bounds.width() > 0.0
            && bounds.height() > 0.0
        {
            let paint = self.shape_paint(fill, style.opacity * style.fill_opacity, bounds)?;
            pixmap.fill_path(path, &paint, FillRule::Winding, style.transform, None);
        }
        if let Some(brush) = style.stroke
            && style.stroke_width > 0.0
        {
            let paint = self.shape_paint(brush, style.opacity * style.stroke_opacity, bounds)?;
            let stroke = Stroke {
                width: style.stroke_width,
                line_cap: style.line_cap,
                ..Stroke::default()
            };
            pixmap.stroke_path(path, &paint, &stroke, style.transform, None);
        }
        Ok(())
    }
}

// Window reflections share a gradient in unit coordinates. Map it to the
// unstroked bounds before tiny-skia applies the shape's own transform.
fn radial_paint(node: &dyn Node, opacity: f32, bounds: Rect) -> anyhow::Result<Paint<'static>> {
    anyhow::ensure!(
        node.get_name() == "radialGradient",
        "unsupported artwork paint server"
    );
    let mut stops = Vec::new();
    for child in node.get_children().into_iter().flatten() {
        let stop = child.as_ref();
        let offset = length(stop, "offset", 1.0, 1.0, 0.0);
        let mut color = color(attribute(stop, "stop-color").unwrap_or("black"))?
            .context("missing gradient color")?;
        color.set_alpha(
            (color.alpha() * number(stop, "stop-opacity", 1.0) * opacity).clamp(0.0, 1.0),
        );
        stops.push(GradientStop::new(offset, color));
    }
    let center = Point::from_xy(0.5, 0.5);
    let transform =
        Transform::from_bbox(bounds.to_non_zero_rect().context("empty gradient bounds")?);
    let shader = RadialGradient::new(center, 0.0, center, 0.5, stops, SpreadMode::Pad, transform)
        .context("invalid radial gradient")?;
    Ok(Paint {
        shader,
        ..Paint::default()
    })
}

struct Bounds {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

impl Bounds {
    fn new(pixmap: &Pixmap, path: &Path, transform: Transform, outset: f32) -> Option<Self> {
        let bounds = path.bounds().transform(transform)?;
        let x = (bounds.left() - outset).floor().max(0.0) as i32;
        let y = (bounds.top() - outset).floor().max(0.0) as i32;
        let right = (bounds.right() + outset).ceil().min(pixmap.width() as f32) as i32;
        let bottom = (bounds.bottom() + outset)
            .ceil()
            .min(pixmap.height() as f32) as i32;
        (x < right && y < bottom).then(|| Self {
            x,
            y,
            width: (right - x) as u32,
            height: (bottom - y) as u32,
        })
    }

    fn with_halo(self, radius: u32) -> anyhow::Result<Self> {
        let width = self.width.saturating_add(radius.saturating_mul(2));
        let height = self.height.saturating_add(radius.saturating_mul(2));
        anyhow::ensure!(
            f64::from(width) * f64::from(height) <= super::MAX_PIXELS,
            "artwork filter layer is too large"
        );
        Ok(Self {
            x: self.x - radius as i32,
            y: self.y - radius as i32,
            width,
            height,
        })
    }

    fn layer<'a>(&self, mut style: Style<'a>) -> anyhow::Result<(Pixmap, Style<'a>)> {
        style.transform = style
            .transform
            .post_translate(-(self.x as f32), -(self.y as f32));
        Ok((
            Pixmap::new(self.width, self.height).context("could not allocate artwork layer")?,
            style,
        ))
    }

    fn composite(&self, pixmap: &mut Pixmap, layer: &Pixmap, opacity: f32) {
        pixmap.draw_pixmap(
            self.x,
            self.y,
            layer.as_ref(),
            &PixmapPaint {
                opacity,
                ..PixmapPaint::default()
            },
            Transform::identity(),
            None,
        );
    }
}

/// Three box passes approximate a Gaussian with bounded work at large radii.
fn blur(pixmap: &mut Pixmap, sigma: f32) {
    let width = pixmap.width() as usize;
    let height = pixmap.height() as usize;
    let ideal = (4.0 * sigma * sigma + 1.0).sqrt();
    let lower = ((ideal.floor() as usize).saturating_sub(1) | 1).min(width.max(height) * 2 + 1);
    let upper = lower + 2;
    let lower_passes = ((3.0 * (lower * lower + 4 * lower + 3) as f32 - 12.0 * sigma * sigma)
        / (4 * lower + 4) as f32)
        .round()
        .clamp(0.0, 3.0) as usize;
    let mut scratch = vec![0; pixmap.data().len()];
    for pass in 0..3 {
        let radius = if pass < lower_passes {
            lower / 2
        } else {
            upper / 2
        };
        box_axis(pixmap.data(), &mut scratch, width, height, 1, width, radius);
        box_axis(&scratch, pixmap.data_mut(), height, width, width, 1, radius);
    }
}

fn box_axis(
    source: &[u8],
    target: &mut [u8],
    length: usize,
    lines: usize,
    stride: usize,
    step: usize,
    radius: usize,
) {
    let divisor = (radius * 2 + 1) as u32;
    for line in 0..lines {
        let index = |offset| (line * step + offset * stride) * 4;
        let mut sum = [0u32; 4];
        for i in 0..length.min(radius + 1) {
            for (sum, value) in sum.iter_mut().zip(&source[index(i)..index(i) + 4]) {
                *sum += u32::from(*value);
            }
        }
        for i in 0..length {
            for (value, sum) in target[index(i)..index(i) + 4].iter_mut().zip(sum) {
                *value = ((sum + divisor / 2) / divisor) as u8;
            }
            if let Some(left) = i.checked_sub(radius) {
                for (sum, value) in sum.iter_mut().zip(&source[index(left)..index(left) + 4]) {
                    *sum -= u32::from(*value);
                }
            }
            let right = i + radius + 1;
            if right < length {
                for (sum, value) in sum.iter_mut().zip(&source[index(right)..index(right) + 4]) {
                    *sum += u32::from(*value);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
