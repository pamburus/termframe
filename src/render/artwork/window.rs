use std::collections::HashMap;

use csscolorparser::Color;
use svgkit::{Node, node::element};

use super::resources::{RoundToPrecision, background_opacity, url, xml_text};
use crate::{
    config::types::Number,
    config::winstyle::{
        EllipseOverlay, LineCap, WindowButton, WindowButtonIconKind, WindowButtonShape,
        WindowButtonsPosition,
    },
    render::{Padding, PaintOptions},
};

/// The window layers, in paint order around the terminal screen.
pub struct WindowLayers {
    /// Size of the whole picture, including the window, in pixels.
    pub size: (f32, f32),
    /// Placement of the window in the picture.
    pub transform: String,
    /// Shadow below the window.
    pub shadow: Vec<Box<dyn Node>>,
    /// Window body background.
    pub background: element::Rectangle,
    /// Title bar background, with the clip path it is drawn through.
    pub header: Vec<Box<dyn Node>>,
    /// Reference to the clip path of the title bar.
    pub header_clip: String,
    /// Line between the title bar and the terminal, if any.
    pub divider: Option<element::Line>,
    /// Title and buttons.
    pub decorations: Vec<Box<dyn Node>>,
    /// Outer and inner frame borders, painted above the terminal.
    pub border: [element::Rectangle; 2],
    /// Window body shape.
    pub shape: element::Rectangle,
    /// Vertical origin of the terminal inside the window.
    pub terminal_top: f32,
    pub(super) visible_title: Option<String>,
}

/// Window artwork prepared for one stationary window around multiple screens.
pub(in crate::render) struct SharedWindow {
    pub(in crate::render) size: (f32, f32),
    pub(in crate::render) transform: String,
    pub(in crate::render) backdrop: element::Group,
    pub(in crate::render) viewport: TerminalViewport,
    pub(in crate::render) overlay: element::Group,
}

pub(in crate::render) struct TerminalViewport {
    pub(in crate::render) top: f32,
    pub(in crate::render) clip: element::ClipPath,
    pub(in crate::render) clip_path: String,
}

impl WindowLayers {
    /// Adds the layers painted below the screen to the group.
    pub fn underlay(&self, mut group: element::Group) -> element::Group {
        for node in &self.shadow {
            group = group.add(node.clone());
        }
        group = group.add(self.background.clone());
        for node in &self.header {
            group = group.add(node.clone());
        }
        if let Some(divider) = &self.divider {
            group = group.add(divider.clone());
        }
        for node in &self.decorations {
            group = group.add(node.clone());
        }
        group
    }

    /// Adds the layers painted above the screen to the group.
    pub fn overlay(&self, group: element::Group) -> element::Group {
        let [outer, inner] = &self.border;
        group.add(outer.clone()).add(inner.clone())
    }

    /// Prepares the window around independently painted terminal backgrounds and screens.
    pub(in crate::render) fn into_shared(mut self, clip_id: &str) -> SharedWindow {
        // Only the header keeps the window background. A centered divider straddles the
        // screen's top edge and must be painted above the clipped terminal.
        let divider = self.divider.take();
        self.background
            .assign("clip-path", self.header_clip.as_str());
        let backdrop = self.underlay(element::Group::new());
        let mut overlay = element::Group::new();
        if let Some(divider) = divider {
            overlay = overlay.add(divider);
        }
        let overlay = self.overlay(overlay);
        SharedWindow {
            size: self.size,
            transform: self.transform,
            backdrop,
            viewport: TerminalViewport {
                top: self.terminal_top,
                clip: element::ClipPath::new().set("id", clip_id).add(self.shape),
                clip_path: format!("url(#{clip_id})"),
            },
            overlay,
        }
    }

    /// Returns the window with the screen inside it.
    pub(in crate::render) fn around(&self, screen: element::SVG) -> (element::Group, usize) {
        let underlay = self.underlay(element::Group::new());
        let terminal_index = underlay.get_children().map_or(0, |children| children.len());
        let group = self
            .overlay(underlay.add(screen))
            .set("transform", self.transform.as_str());
        (group, terminal_index)
    }
}
///
/// # Arguments
///
/// * `width` - Total window width
/// * `button_cfg` - Window buttons configuration
/// * `font_size` - Font size in pixels
/// * `fp` - Floating point precision for rounding
///
/// # Returns
///
/// The width available for centered text after accounting for buttons on both sides.
pub(in crate::render) fn calculate_available_width_for_centered_text(
    width: f32,
    button_cfg: &crate::config::winstyle::WindowButtons,
    font_size: f32,
    fp: u8,
) -> f32 {
    let mut left_extent: f32 = 0.0;
    let mut right_extent: f32 = 0.0;
    let button_size_px: f32 = button_cfg.size.f32().r2p(fp);
    let button_margin: f32 = font_size * 0.2;

    for button in &button_cfg.items {
        let button_offset_px: f32 = button.offset.f32().r2p(fp);
        let button_extent: f32 = button_offset_px + button_size_px / 2.0 + button_margin;
        match button_cfg.position {
            WindowButtonsPosition::Left => {
                left_extent = left_extent.max(button_extent);
            }
            WindowButtonsPosition::Right => {
                right_extent = right_extent.max(button_extent);
            }
        }
    }

    let max_extent: f32 = left_extent.max(right_extent);
    (width - 2.0 * max_extent).max(0.0)
}

/// Estimates the display width of a character for proportional fonts.
///
/// Returns a width multiplier relative to the average character width.
/// Most characters are ~1.0x, but some like 'i', 'l', 'm', 'w' have different widths.
pub(in crate::render) fn estimate_char_width(ch: char) -> f32 {
    match ch {
        // Very narrow characters (about 0.4x)
        'i' | 'j' | 'l' | '!' | ',' | '.' | ':' | ';' | '\'' | '"' => 0.4,
        // Narrow characters (about 0.6x)
        'f' | 'r' | 't' | '(' | ')' | '[' | ']' | '{' | '}' | '/' | '\\' => 0.6,
        // Wide characters (about 1.3x)
        'm' | 'w' | 'W' => 1.3,
        // Regular width (1.0x)
        _ => 1.0,
    }
}

pub(super) fn fit_title(
    window: &crate::config::winstyle::Window,
    width: f32,
    size: f32,
    advance: f32,
    fp: u8,
    title: &str,
) -> String {
    let available = calculate_available_width_for_centered_text(width, &window.buttons, size, fp);
    trim_text_to_width(
        &xml_text(title, "title", ""),
        available,
        size * advance,
        "…",
    )
}

/// Trims text to fit within available width, adding ellipsis if truncated.
///
/// # Arguments
///
/// * `text` - The text to trim
/// * `available_width` - Total width available for the text
/// * `char_width` - Width of a single character (font_size * font.metrics.width)
/// * `ellipsis` - String to append when text is truncated
///
/// # Returns
///
/// The original text if it fits, or a truncated version with ellipsis if it doesn't.
/// Returns empty string if available_width is too small.
pub(in crate::render) fn trim_text_to_width(
    text: &str,
    available_width: f32,
    char_width: f32,
    ellipsis: &str,
) -> String {
    if available_width <= 0.0 || char_width <= 0.0 {
        return String::new();
    }

    let chars: Vec<char> = text.chars().collect();
    // Add fixed safety gaps: at least 3 characters width from each side to prevent overlap
    let padding: f32 = char_width * 0.1;
    let safety_gap: f32 = char_width * 3.0;
    let usable_width: f32 = (available_width - padding * 2.0 - safety_gap * 2.0).max(0.0);

    if usable_width <= 0.0 {
        return String::new();
    }

    // Calculate the actual width of the text considering proportional font widths
    let mut current_width = 0.0;
    let mut fits_until = 0;

    for (i, &ch) in chars.iter().enumerate() {
        let ch_width = char_width * estimate_char_width(ch);
        if current_width + ch_width > usable_width {
            break;
        }
        current_width += ch_width;
        fits_until = i + 1;
    }

    if fits_until >= chars.len() {
        return text.to_string();
    }

    // Calculate how much space the ellipsis takes
    let ellipsis_width: f32 = ellipsis
        .chars()
        .map(|ch| char_width * estimate_char_width(ch))
        .sum();

    if ellipsis_width > usable_width {
        return String::new();
    }

    // Trim text to make room for ellipsis
    let available_for_text = usable_width - ellipsis_width;
    let mut current_width = 0.0;
    let mut trim_count = 0;

    for &ch in chars.iter() {
        let ch_width = char_width * estimate_char_width(ch);
        if current_width + ch_width > available_for_text {
            break;
        }
        current_width += ch_width;
        trim_count += 1;
    }

    if trim_count > 0 {
        let trimmed_chars = &chars[..trim_count.min(chars.len())];
        format!("{}{}", trimmed_chars.iter().collect::<String>(), ellipsis)
    } else {
        ellipsis.to_string()
    }
}

/// Creates an SVG representation of a window with the given options.
///
/// The ids of its definitions start with `scope`.
pub(in crate::render) fn make_window(
    opt: &PaintOptions,
    bg: &Color,
    margin: Padding,
    (width, height): (f32, f32),
    scope: &str,
) -> WindowLayers {
    let scoped_id = |name: &str| format!("{scope}{name}");
    let cfg = &opt.drawing;
    let fp = cfg.precision; // floating point precision
    let height = (height + opt.window.header.height).r2p(fp);
    let border = &opt.window.border;

    let transform = format!("translate({mx},{my})", mx = margin.left, my = margin.top);
    let size = (
        (width + margin.left + margin.right).r2p(fp),
        (height + margin.top + margin.bottom).r2p(fp),
    );

    let mut shadow_layers: Vec<Box<dyn Node>> = Vec::new();

    let bg_opacity = background_opacity(cfg);

    // the window shape, shared by the shadow, the shadow mask and the background
    let radius = border.radius.r2p(fp);
    let body = || {
        element::Rectangle::new()
            .set("width", width)
            .set("height", height)
            .set("rx", radius)
            .set("ry", radius)
    };

    // shadow
    if cfg.window.shadow && opt.window.shadow.enabled {
        let shadow = &opt.window.shadow;
        let (x, y) = (shadow.x.r2p(fp), shadow.y.r2p(fp));
        let blur = shadow.blur.r2p(fp);
        let shadow_id = scoped_id("shadow");
        let region = blur_region([x, y, x + width, y + height], blur, fp);
        let (sx, sy, sw, sh) = region;
        shadow_layers.push(
            blur_filter(region, blur)
                .set("id", shadow_id.as_str())
                .into(),
        );
        let mut shadow_rect = body()
            .set("x", x)
            .set("y", y)
            .set(
                "fill",
                shadow.color.resolve(opt.mode).to_css_hex().to_string(),
            )
            .set("filter", format!("url(#{shadow_id})"));
        // Keep the shadow outside the window, so that it does not show through
        // the window body when the background is not fully opaque.
        if bg_opacity.is_some() {
            let mask_id = scoped_id("shadow-mask");
            shadow_layers.push(
                element::Mask::new()
                    .set("id", mask_id.as_str())
                    .set("maskUnits", "userSpaceOnUse")
                    .set("x", sx)
                    .set("y", sy)
                    .set("width", sw)
                    .set("height", sh)
                    .add(
                        element::Rectangle::new()
                            .set("x", sx)
                            .set("y", sy)
                            .set("width", sw)
                            .set("height", sh)
                            .set("fill", "white"),
                    )
                    .add(body().set("fill", "black"))
                    .into(),
            );
            shadow_rect = shadow_rect.set("mask", format!("url(#{mask_id})"));
        }
        shadow_layers.push(shadow_rect.into());
    }

    let header_id = scoped_id("header");

    // background
    let mut background = body().set("fill", bg.to_css_hex().to_string());
    if let Some(opacity) = bg_opacity {
        background = background.set("fill-opacity", opacity);
    }

    // header
    let header = &opt.window.header;
    let mut header_layers: Vec<Box<dyn Node>> = Vec::new();
    header_layers.push(
        element::ClipPath::new()
            .set("id", header_id.as_str())
            .add(
                element::Rectangle::new()
                    .set("width", width)
                    .set("height", header.height.r2p(fp)),
            )
            .into(),
    );
    let header_shape = element::Rectangle::new()
        .set("rx", radius)
        .set("ry", radius)
        .set("width", width)
        .set("height", 2.0 * header.height.r2p(fp))
        .set("clip-path", format!("url(#{header_id})"));
    // Keep the title bar on an opaque background, so that a translucent header color
    // looks the same whatever the background opacity is.
    if bg_opacity.is_some() {
        header_layers.push(
            header_shape
                .clone()
                .set("fill", bg.to_css_hex().to_string())
                .into(),
        );
    }
    header_layers.push(
        header_shape
            .set(
                "fill",
                header.color.resolve(opt.mode).to_css_hex().to_string(),
            )
            .into(),
    );
    let divider = header.border.as_ref().map(|border| {
        let thickness = border.width.r2p(fp);
        let bottom = header.height.r2p(fp);
        let y = if border.inset {
            bottom - thickness / 2.0
        } else {
            bottom
        };
        element::Line::new()
            .set("x1", "0")
            .set("x2", width)
            .set("y1", y)
            .set("y2", y)
            .set(
                "stroke",
                border.color.resolve(opt.mode).to_css_hex().to_string(),
            )
            .set("stroke-width", thickness)
    });
    let mut decorations: Vec<Box<dyn Node>> = Vec::new();

    let hh2 = (opt.window.header.height / 2.0).r2p(fp);

    let mut visible_title = None;
    // title
    if let Some(title) = &opt.title {
        let cfg = &opt.window.title;
        let title = fit_title(
            &opt.window,
            width,
            opt.font.size,
            opt.font.metrics.width,
            fp,
            title,
        );
        if !title.is_empty() {
            let mut title_elem = element::Text::new(&title)
                .set("x", (width / 2.0).r2p(fp))
                .set("y", (hh2).r2p(fp))
                .set("fill", cfg.color.resolve(opt.mode).to_css_hex().to_string())
                .set("font-size", cfg.font.size.r2p(fp))
                .set(
                    "font-family",
                    xml_text(
                        &super::font::css_family_list(&cfg.font.family),
                        "title font family",
                        "",
                    )
                    .into_owned(),
                )
                .set("text-anchor", "middle")
                .set("dominant-baseline", "central");
            cfg.font.weight.iter().for_each(|weight| {
                title_elem.assign(
                    "font-weight",
                    xml_text(weight, "title font weight", "").into_owned(),
                );
            });
            decorations.push(title_elem.into());
            visible_title = Some(title);
        }
    }

    // buttons
    decorations.push(make_buttons(opt, width, scope).into());

    // Frame border stays above the terminal content.
    let gap = border.width + border.gap.unwrap_or_default();
    let outer = element::Rectangle::new()
        .set("width", (width + 0.0).r2p(fp))
        .set("height", (height + 0.0).r2p(fp))
        .set("fill", "none")
        .set(
            "stroke",
            border
                .colors
                .outer
                .resolve(opt.mode)
                .to_css_hex()
                .to_string(),
        )
        .set("stroke-width", border.width.r2p(fp))
        .set("rx", (border.radius + 0.0).r2p(fp))
        .set("ry", (border.radius + 0.0).r2p(fp));
    let inner = element::Rectangle::new()
        .set("width", (width - gap * 2.0).r2p(fp))
        .set("height", (height - gap * 2.0).r2p(fp))
        .set("x", gap.r2p(fp))
        .set("y", gap.r2p(fp))
        .set("fill", "none")
        .set(
            "stroke",
            border
                .colors
                .inner
                .resolve(opt.mode)
                .to_css_hex()
                .to_string(),
        )
        .set("stroke-width", border.width.r2p(fp))
        .set("rx", (border.radius - gap).r2p(fp))
        .set("ry", (border.radius - gap).r2p(fp));
    WindowLayers {
        size,
        transform,
        shadow: shadow_layers,
        background,
        header: header_layers,
        header_clip: format!("url(#{header_id})"),
        divider,
        decorations,
        border: [outer, inner],
        shape: body(),
        terminal_top: header.height.r2p(fp),
        visible_title,
    }
}

/// Creates the window buttons for the SVG representation.
///
/// # Arguments
///
/// * `opt` - A reference to the `Options` struct containing configuration settings.
/// * `width` - The width of the window.
///
/// # Returns
///
/// A `Group` element containing the window buttons.
pub(in crate::render) fn make_buttons(
    opt: &PaintOptions,
    width: f32,
    scope: &str,
) -> element::Group {
    let cfg = &opt.window.buttons;
    let fp = opt.drawing.precision; // floating point precision

    let (x, factor) = match cfg.position {
        WindowButtonsPosition::Left => (0.0, 1.0),
        WindowButtonsPosition::Right => (width, -1.0),
    };
    let y = (opt.window.header.height / 2.0).r2p(fp);

    let mut group = element::Group::new();
    let mut shared = SharedNames {
        scope: scope.to_owned(),
        names: HashMap::new(),
    };

    // The shapes of a button centered at (x, y), grown by `grow` on every side,
    // or shrunk down to nothing at most, with their bounds as drawn.
    let circle = |x: f32, y: f32, grow: f32| {
        let r = (f32::from(cfg.size) + grow).max(0.0).r2p(fp);
        let (x, y) = (x.r2p(fp), y.r2p(fp));
        let node = element::Circle::new().set("cx", x).set("cy", y).set("r", r);
        (node, [x - r, y - r, x + r, y + r])
    };
    let square = |x: f32, y: f32, grow: f32| {
        let size = (f32::from(cfg.size) + grow * 2.0).max(0.0);
        let (x, y) = ((x - size / 2.0).r2p(fp), (y - size / 2.0).r2p(fp));
        let size = size.r2p(fp);
        let mut node = element::Rectangle::new()
            .set("x", x)
            .set("y", y)
            .set("width", size)
            .set("height", size);
        if let Some(r) = cfg.roundness {
            let r = (r + grow).max(0.0);
            node = node.set("rx", r.r2p(fp)).set("ry", r.r2p(fp));
        }
        (node, [x, y, x + size, y + size])
    };

    // All shadows go under all buttons, so a shadow that reaches a neighbor never covers it.
    for button in &cfg.items {
        let x = (x + factor * button.offset).r2p(fp);
        let (shared, group) = (&mut shared, &mut group);
        match &cfg.shape {
            Some(WindowButtonShape::Circle) => {
                append_button_shadow(opt, button, circle, (x, y), shared, group)
            }
            Some(WindowButtonShape::Square) => {
                append_button_shadow(opt, button, square, (x, y), shared, group)
            }
            None => {}
        }
    }

    for button in &cfg.items {
        let x = (x + factor * button.offset).r2p(fp);

        match &cfg.shape {
            Some(WindowButtonShape::Circle) => {
                append_button(opt, button, circle, (x, y), &mut shared, &mut group);
            }
            Some(WindowButtonShape::Square) => {
                append_button(opt, button, square, (x, y), &mut shared, &mut group);
            }
            None => {}
        }

        if let Some(icon) = &button.icon {
            let mut path = match icon.kind {
                WindowButtonIconKind::Close => element::Path::new().set(
                    "d",
                    format!(
                        "M{x1},{y1} {x2},{y2} M{x1},{y2} {x2},{y1}",
                        x1 = (x - icon.size / 2.0).r2p(fp),
                        y1 = (y - icon.size / 2.0).r2p(fp),
                        x2 = (x + icon.size / 2.0).r2p(fp),
                        y2 = (y + icon.size / 2.0).r2p(fp),
                    ),
                ),
                WindowButtonIconKind::Minimize => element::Path::new().set(
                    "d",
                    format!(
                        "M{x1},{y1} {x2},{y1}",
                        x1 = (x - icon.size / 2.0).r2p(fp),
                        y1 = y.r2p(fp),
                        x2 = (x + icon.size / 2.0).r2p(fp),
                    ),
                ),
                WindowButtonIconKind::Maximize => {
                    let r = icon.roundness.map(Number::f32).unwrap_or(2.0);
                    let x1 = (x - icon.size / 2.0).r2p(fp);
                    let x4 = (x + icon.size / 2.0).r2p(fp);
                    let x2 = (x1 + r).r2p(fp);
                    let x3 = (x4 - r).r2p(fp);
                    let y1 = (y - icon.size / 2.0).r2p(fp);
                    let y4 = (y + icon.size / 2.0).r2p(fp);
                    let y2 = (y1 + r).r2p(fp);
                    let y3 = (y4 - r).r2p(fp);

                    element::Path::new().set("d",format!("M{x2},{y1} L{x3},{y1} Q{x4},{y1},{x4},{y2} L{x4},{y3} Q{x4},{y4},{x3},{y4} L{x2},{y4} Q{x1},{y4},{x1},{y3} L{x1},{y2} Q{x1},{y1},{x2},{y1}"))
                }
            };

            path.assign("fill", "none");
            path.assign(
                "stroke",
                icon.stroke.resolve(opt.mode).to_css_hex().to_string(),
            );
            if let Some(stroke_width) = icon.stroke_width {
                path.assign("stroke-width", stroke_width.r2p(fp));
            }
            icon.stroke_linecap.iter().for_each(|linecap| {
                let value = match linecap {
                    LineCap::Round => "round",
                    LineCap::Square => "square",
                    LineCap::Butt => "butt",
                };
                path.assign("stroke-linecap", value);
            });

            group.append(path);
        }
    }

    group
}

/// Appends the shape of a window button centered at `center` with its style, without its shadow,
/// which goes under all buttons.
///
/// `shape` makes the button's shape at a center, grown on every side, with its bounds as drawn.
/// `shared` holds the ids of the definitions the buttons share, which are appended only once.
fn append_button<N: svgkit::Node + Clone>(
    opt: &PaintOptions,
    cfg: &WindowButton,
    shape: impl Fn(f32, f32, f32) -> (N, [f32; 4]),
    center: (f32, f32),
    shared: &mut SharedNames,
    group: &mut element::Group,
) {
    let (node, bounds) = shape(center.0, center.1, 0.0);
    append_button_shape(opt, cfg, node, bounds, shared, group);
}

/// Appends the shadow of a window button, if it has one that is not fully transparent,
/// with the same arguments as [`append_button`]. It goes under all buttons, drawn before them.
fn append_button_shadow<N: svgkit::Node>(
    opt: &PaintOptions,
    cfg: &WindowButton,
    shape: impl Fn(f32, f32, f32) -> (N, [f32; 4]),
    center: (f32, f32),
    shared: &mut SharedNames,
    group: &mut element::Group,
) {
    let fp = opt.drawing.precision; // floating point precision

    let Some(shadow) = &cfg.shadow else {
        return;
    };
    let color = shadow.color.resolve(opt.mode);
    if color.a == 0.0 {
        return;
    }

    let (x, y) = (center.0 + shadow.x, center.1 + shadow.y);
    let (mut node, bounds) = shape(x, y, shadow.spread.into());
    let [left, top, right, bottom] = bounds;
    if right <= left || bottom <= top {
        return;
    }
    node.assign("fill", color.to_css_hex().to_string());

    let blur = shadow.blur.r2p(fp);
    if blur > 0.0 {
        let (half_width, half_height) = ((right - left) / 2.0, (bottom - top) / 2.0);
        let filter = relative_blur_filter(blur, 0.0, half_width, half_height);
        node.assign("filter", url(&append_shared("blur", filter, shared, group)));
    }

    group.append(node);
}

/// Returns the region `(x, y, width, height)` of a filter that blurs a shape by `blur`.
///
/// It covers three standard deviations of the blur around the shape's bounds `[left, top, right, bottom]`,
/// where the blur fades out. Pass the bounds and the blur as drawn, already rounded, so that rounding
/// cannot move the shape closer to the edge of the region.
fn blur_region(bounds: [f32; 4], blur: f32, fp: u8) -> (f32, f32, f32, f32) {
    let [left, top, right, bottom] = bounds;
    let spread = blur * 3.0;
    (
        left - spread,
        top - spread,
        right - left + spread * 2.0,
        bottom - top + spread * 2.0,
    )
        .r2p(fp)
}

/// Returns a filter without an id that blurs by `blur` within the region `(x, y, width, height)`.
fn blur_filter(region: (f32, f32, f32, f32), blur: f32) -> element::Filter {
    let (x, y, width, height) = region;
    element::Filter::new()
        .set("filterUnits", "userSpaceOnUse")
        .set("x", x)
        .set("y", y)
        .set("width", width)
        .set("height", height)
        .add(element::FilterEffectGaussianBlur::new().set("stdDeviation", blur))
}

/// Appends the shape of a window button with its style, and its overlays over it.
///
/// The overlays cover the fill only: with overlays, the stroke goes on a copy of the shape drawn last.
/// `bounds` are the shape's bounds `[left, top, right, bottom]` as drawn.
fn append_button_shape<N: svgkit::Node + Clone>(
    opt: &PaintOptions,
    cfg: &WindowButton,
    shape: N,
    bounds: [f32; 4],
    shared: &mut SharedNames,
    group: &mut element::Group,
) {
    let fp = opt.drawing.precision; // floating point precision

    let fill = (cfg.fill.as_ref()).map_or("none".into(), |fill| {
        fill.resolve(opt.mode).to_css_hex().to_string()
    });
    let layers =
        (cfg.overlay.as_ref()).map_or(&[][..], |overlay| overlay.resolve(opt.mode).as_slice());
    if layers.is_empty() {
        let mut node = shape;
        node.assign("fill", fill);
        set_button_stroke(opt, cfg, &mut node);
        group.append(node);
        return;
    }

    let mut node = Clone::clone(&shape);
    node.assign("fill", fill);
    group.append(node);

    let clip = element::ClipPath::new().add(Clone::clone(&shape));
    let clip = append_shared("clip", clip, shared, group);
    let mut overlays = element::Group::new().set("clip-path", url(&clip));
    for layer in layers {
        if let Some(ellipse) = ellipse_overlay(layer, bounds, fp, shared, group) {
            overlays.append(ellipse);
        }
    }
    group.append(overlays);

    if cfg.stroke.is_some() {
        let mut node = shape;
        node.assign("fill", "none");
        set_button_stroke(opt, cfg, &mut node);
        group.append(node);
    }
}

/// Object bounding box coordinates let different ellipses share one gradient.
fn ellipse_paint(
    cfg: &EllipseOverlay,
    shared: &mut SharedNames,
    group: &mut element::Group,
) -> String {
    if cfg.radial_opacity.is_empty() {
        return cfg.color.to_css_hex().to_string();
    }

    let color = Color {
        a: 1.0,
        ..*cfg.color
    }
    .to_css_hex()
    .to_string();
    let mut gradient = element::RadialGradient::new();
    for [offset, opacity] in cfg.radial_opacity.iter() {
        let mut stop = element::Stop::new()
            .set("offset", format!("{}%", offset.get()))
            .set("stop-color", color.as_str());
        let alpha = cfg.color.a * f32::from(opacity.get()) / 100.0;
        if alpha < 1.0 {
            stop.assign("stop-opacity", alpha);
        }
        gradient.append(stop);
    }
    url(&append_shared("g", gradient, shared, group))
}

/// Returns an ellipse overlay placed relative to the center of `bounds` `[left, top, right, bottom]`,
/// and appends its filter to `group` unless `shared` says it is there already.
///
/// Returns none for an ellipse that a radius rounded to zero at the precision setting makes invisible.
fn ellipse_overlay(
    cfg: &EllipseOverlay,
    bounds: [f32; 4],
    fp: u8,
    shared: &mut SharedNames,
    group: &mut element::Group,
) -> Option<element::Ellipse> {
    let [left, top, right, bottom] = bounds;
    let geometry = &cfg.ellipse;
    let cx = ((left + right) / 2.0 + f32::from(geometry.cx)).r2p(fp);
    let cy = ((top + bottom) / 2.0 + f32::from(geometry.cy)).r2p(fp);
    let radii = (geometry.rx.f32(), geometry.ry.f32());
    let (rx, ry) = (radii.0.r2p(fp), radii.1.r2p(fp));
    if rx <= 0.0 || ry <= 0.0 {
        log::warn!("leaving out a button overlay ellipse with radii {radii:?} rounded to zero");
        return None;
    }
    let color = ellipse_paint(cfg, shared, group);

    let node = element::Ellipse::new()
        .set("cx", cx)
        .set("cy", cy)
        .set("rx", rx)
        .set("ry", ry);
    let (mut node, extent) = match cfg.width {
        Some(stroke_width) => {
            let stroke_width = stroke_width.r2p(fp);
            let node = node
                .set("fill", "none")
                .set("stroke", color)
                .set("stroke-width", stroke_width);
            (node, stroke_width / 2.0)
        }
        None => (node.set("fill", color), 0.0),
    };

    let blur = cfg.blur.r2p(fp);
    if blur > 0.0 {
        let filter = relative_blur_filter(blur, extent, rx, ry);
        node = node.set("filter", url(&append_shared("blur", filter, shared, group)));
    }

    Some(node)
}

/// Returns a filter without an id that blurs by `blur` a shape whose bounds are `half_width` and `half_height`
/// from its center.
///
/// Its region is relative to the shape's bounds and covers three standard deviations of the blur around
/// them, plus `extent` for an outline, so the same filter fits the same shape anywhere.
/// Margins up to the default ten percent of the bounds keep the default region.
fn relative_blur_filter(
    blur: f32,
    extent: f32,
    half_width: f32,
    half_height: f32,
) -> element::Filter {
    let margin = blur * 3.0 + extent;
    let percent = |half: f32| (margin / (half * 2.0) * 100.0).ceil();
    let (x, y) = (percent(half_width), percent(half_height));
    let mut filter = element::Filter::new();
    if x > 10.0 || y > 10.0 {
        let (x, y) = (x.max(10.0), y.max(10.0));
        filter = filter
            .set("x", format!("-{x}%"))
            .set("y", format!("-{y}%"))
            .set("width", format!("{}%", 100.0 + x * 2.0))
            .set("height", format!("{}%", 100.0 + y * 2.0));
    }
    filter.add(element::FilterEffectGaussianBlur::new().set("stdDeviation", blur))
}

/// Names of the definitions that the window buttons already hold.
struct SharedNames {
    /// Prefix of every name, unique to the window it is in among the windows of one document.
    scope: String,
    names: HashMap<String, String>,
}

/// Appends `definition` to `group` unless `shared` says
/// it is there already, and returns the name to pass to [`url`].
///
/// Definitions with the same content get the same name, so each is written once.
fn append_shared<N>(
    prefix: &str,
    definition: N,
    shared: &mut SharedNames,
    group: &mut element::Group,
) -> String
where
    N: svgkit::Node,
{
    let markup = definition.to_string();
    if let Some(name) = shared.names.get(&markup) {
        return name.clone();
    }
    let name = format!("{}{prefix}{}", shared.scope, shared.names.len());
    let mut definition = definition;
    definition.assign("id", name.as_str());
    group.append(definition);
    shared.names.insert(markup, name.clone());
    name
}

/// Sets the stroke of a window button.
fn set_button_stroke<N: svgkit::Node>(opt: &PaintOptions, cfg: &WindowButton, node: &mut N) {
    let fp = opt.drawing.precision; // floating point precision

    if let Some(stroke) = &cfg.stroke {
        node.assign("stroke", stroke.resolve(opt.mode).to_css_hex().to_string());
    }

    if let Some(stroke_width) = cfg.stroke_width {
        node.assign("stroke-width", stroke_width.r2p(fp));
    }
}
