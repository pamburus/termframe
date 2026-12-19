use std::{
    borrow::Cow,
    cmp::{max, min},
    collections::{BTreeMap, HashSet},
    ops::{Range, RangeInclusive},
    rc::Rc,
};

use askama::Template;
use csscolorparser::Color;
use indexmap::IndexSet;
use svg::{Document, Node, node::element};
use termwiz::{
    cell::{CellAttributes, Intensity, Underline},
    cellcluster::CellCluster,
    color::{ColorAttribute, SrgbaTuple},
    surface::{Line, Surface, line::CellRef},
};

use super::{
    DrawingOptions, FontFace, FontStyle, FontWeight, Padding, PaintOptions, Render, Theme, glyphs,
};
use crate::config::{
    types::Number,
    winstyle::{
        BlurredEllipse, LineCap, WindowButton, WindowButtonIconKind, WindowButtonShape,
        WindowButtonsPosition,
    },
};

use crate::{Convert, term::ScreenRef};

pub use super::{Options, Result};

// sub-modules
pub mod animation;

/// A renderer for generating SVG representations of terminal surfaces.
pub struct SvgRenderer {
    options: PaintOptions,
    window_margin: Padding,
    background: Option<Color>,
    foreground: Option<Color>,
}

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
}

/// Window artwork prepared for one stationary window around multiple screens.
struct SharedWindow {
    size: (f32, f32),
    transform: String,
    backdrop: element::Group,
    viewport: TerminalViewport,
    overlay: element::Group,
}

struct TerminalViewport {
    top: f32,
    clip: element::ClipPath,
    clip_path: String,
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

impl Layers {
    /// Puts the layers together into a standalone document, inside the window if there is one.
    fn into_document(
        self,
        window: Option<WindowLayers>,
        font: &super::FontOptions,
    ) -> Result<Document> {
        let (document, size) = match window {
            Some(window) => {
                let screen = self.screen.into_svg(false, Some(window.terminal_top));
                let size = window.size;
                (Document::new().add(window.around(screen)), size)
            }
            None => {
                let size = self.screen.size;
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
    fn into_shared(mut self, clip_id: &str) -> SharedWindow {
        // Only the header keeps the window background. The divider straddles the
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
    fn around(&self, screen: element::SVG) -> element::Group {
        self.overlay(self.underlay(element::Group::new()).add(screen))
            .set("transform", self.transform.as_str())
    }
}

/// Class of the terminal screen element.
const TERMINAL_CLASS: &str = "terminal";

impl From<PaintOptions> for SvgRenderer {
    /// Creates a painter from stable drawing inputs.
    fn from(options: PaintOptions) -> Self {
        let window_margin = options
            .drawing
            .window
            .margin
            .unwrap_or(options.window.margin)
            .resolve()
            .r2p(options.drawing.precision);
        Self {
            window_margin,
            options,
            background: None,
            foreground: None,
        }
    }
}

impl SvgRenderer {
    /// Creates a new `SvgRenderer` with the given options.
    pub fn new(options: Options) -> Self {
        let background = options.background;
        let foreground = options.foreground;
        Self {
            background,
            foreground,
            ..Self::from(PaintOptions::from(options))
        }
    }

    fn bg(&self) -> &Color {
        self.background.as_ref().unwrap_or(&self.options.theme.bg)
    }

    fn fg(&self) -> &Color {
        self.foreground.as_ref().unwrap_or(&self.options.theme.fg)
    }

    /// Renders a screen with its effective colors.
    pub fn render_screen(mut self, screen: ScreenRef<'_>) -> Result<String> {
        self.apply_screen_colors(screen);
        self.render_document(screen.surface)
    }

    fn apply_screen_colors(&mut self, screen: ScreenRef<'_>) {
        self.background = Some(screen.background.convert());
        self.foreground = Some(screen.foreground.convert());
    }

    /// Composes a standalone SVG and writes it to the supplied destination.
    ///
    /// Propagates composition and write errors. The caller flushes the writer.
    pub fn render(&self, surface: &Surface, target: &mut dyn std::io::Write) -> Result<()> {
        Ok(target.write_all(self.render_document(surface)?.as_bytes())?)
    }

    /// Builds a complete SVG document with its final IDs.
    pub fn render_document(&self, surface: &Surface) -> Result<String> {
        let layers = self.render_layers(surface, None, None)?;
        let window = self.render_window(layers.screen.size(), "");
        let doc = layers
            .into_document(window, &self.options.font)?
            .to_string();
        Ok(resolve_ids(&doc))
    }

    /// Renders the window around a screen of the given size, if the window is enabled.
    ///
    /// The ids of its definitions start with `ids`, which keeps them apart from the
    /// definitions of other windows in the same document.
    pub fn render_window(&self, screen: (f32, f32), ids: &str) -> Option<WindowLayers> {
        let opt = &self.options;
        opt.drawing
            .window
            .enabled
            .then(|| make_window(opt, self.bg(), self.window_margin, screen, ids))
    }

    /// Paints a terminal surface into layers for still or animated composition.
    ///
    /// The layers can be reused across frames before the document is serialized.
    ///
    /// The palette rules apply within a container of the given `class`, if any.
    /// The text rows are given to `shared`, if any, to be defined once and referenced.
    pub fn render_layers(
        &self,
        surface: &Surface,
        class: Option<&str>,
        mut shared: Option<&mut dyn SharedDefinitions>,
    ) -> Result<Layers> {
        let opt = &self.options;
        let cfg = &opt.drawing;

        let bg = self.bg();
        let fg = self.fg();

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

        let shapes = super::tracing::trace(dimensions.0, dimensions.1, |x, y| {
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

                    match style {
                        FontStyle::Normal => {}
                        FontStyle::Italic => {
                            span.assign("font-style", "italic");
                        }
                        FontStyle::Oblique => {
                            span.assign("font-style", "oblique");
                        }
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

                    if cluster.attrs.underline() != Underline::None {
                        span = span.set(
                            "text-decoration-style",
                            match cluster.attrs.underline() {
                                Underline::Single => "solid",
                                Underline::Double => "double",
                                Underline::Curly => "wavy",
                                Underline::Dotted => "dotted",
                                Underline::Dashed => "dashed",
                                Underline::None => "",
                            },
                        );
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

        let font_family_list =
            xml_text(&opt.font.family.join(", "), "font family", "").into_owned();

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
}

/// Returns the document with its ids given a prefix unique to it, so that documents placed in the
/// same page, such as dark and light variants, do not refer to each other's elements.
pub(crate) fn resolve_ids(doc: &str) -> String {
    debug_assert!(
        doc.chars()
            .all(|c| is_xml_char(c) || ID_PREFIX.starts_with(c)),
        "text written without dropping the characters XML does not allow"
    );
    let prefix = format!("tf{:08x}-", fnv1a(doc.as_bytes()) as u32);
    debug_assert_eq!(prefix.len(), RESOLVED_PREFIX_LEN);
    doc.replace(ID_PREFIX, &prefix)
}

/// Length of the prefix that [`resolve_ids`] gives the ids.
const RESOLVED_PREFIX_LEN: usize = "tf00000000-".len();

/// Returns the length the text will have once [`resolve_ids`] has given its ids their prefix.
pub fn resolved_len(text: &str) -> usize {
    text.len() + text.matches(ID_PREFIX).count() * (RESOLVED_PREFIX_LEN - ID_PREFIX.len())
}

/// Placeholder for the prefix of element ids, replaced once the whole document is known.
///
/// It is a character XML does not allow, and [`xml_text`] drops such characters from every text
/// written into the document, so it appears nowhere else.
const ID_PREFIX: &str = "\u{1}";

/// Returns the id of an element with the given name.
pub(crate) fn id(name: &str) -> String {
    format!("{ID_PREFIX}{name}")
}

/// Returns a reference to the element with the given name.
fn url(name: &str) -> String {
    format!("url(#{})", id(name))
}

/// Returns the 64-bit FNV-1a hash of the data, which stays the same across builds and platforms.
fn fnv1a(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf29ce484222325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

/// Returns the text with each character XML 1.0 does not allow, which no escaping can represent,
/// replaced by `replacement`, borrowed if there is none.
///
/// Every text written into the document goes through it, so that the document stays well-formed.
fn xml_text<'a>(text: &'a str, what: &str, replacement: &str) -> Cow<'a, str> {
    if text.chars().all(is_xml_char) {
        return Cow::Borrowed(text);
    }
    log::warn!("dropping characters XML does not allow from {what} {text:?}");
    let mut result = String::with_capacity(text.len());
    for c in text.chars() {
        match is_xml_char(c) {
            true => result.push(c),
            false => result.push_str(replacement),
        }
    }
    Cow::Owned(result)
}

/// Returns whether XML 1.0 allows the character in a document.
fn is_xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | ' '..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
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

        let shapes = super::tracing::trace(grid_cols, grid_rows, |x, y| {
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

/// Creates a new SVG container element.
fn container() -> element::SVG {
    let mut container = element::SVG::new();
    container.unassign("xmlns");
    container
}

/// Calculates available width for centered text by accounting for button extents.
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
fn calculate_available_width_for_centered_text(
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
fn estimate_char_width(ch: char) -> f32 {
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
fn trim_text_to_width(text: &str, available_width: f32, char_width: f32, ellipsis: &str) -> String {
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

/// Returns the opacity of the default background, or `None` if it is fully opaque.
pub(crate) fn background_opacity(cfg: &DrawingOptions) -> Option<f32> {
    let opacity = cfg.background_opacity.f32();
    (opacity < 1.0).then(|| opacity.max(0.0).r2p(cfg.precision))
}

/// Creates an SVG representation of a window with the given options.
///
/// The ids of its definitions start with `scope`.
fn make_window(
    opt: &PaintOptions,
    bg: &Color,
    margin: Padding,
    (width, height): (f32, f32),
    scope: &str,
) -> WindowLayers {
    let scoped_id = |name: &str| id(&format!("{scope}{name}"));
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
        element::Line::new()
            .set("x1", "0")
            .set("x2", width)
            .set("y1", header.height.r2p(fp))
            .set("y2", header.height.r2p(fp))
            .set(
                "stroke",
                border.color.resolve(opt.mode).to_css_hex().to_string(),
            )
            .set("stroke-width", border.width.r2p(fp))
    });
    let mut decorations: Vec<Box<dyn Node>> = Vec::new();

    let hh2 = (opt.window.header.height / 2.0).r2p(fp);

    // title
    if let Some(title) = &opt.title {
        let cfg = &opt.window.title;
        let available_width = calculate_available_width_for_centered_text(
            width,
            &opt.window.buttons,
            opt.font.size,
            fp,
        );
        let char_width: f32 = opt.font.size * opt.font.metrics.width;
        let title = trim_text_to_width(
            &xml_text(title, "title", ""),
            available_width,
            char_width,
            "…",
        );
        if !title.is_empty() {
            let mut title_elem = element::Text::new(&title)
                .set("x", (width / 2.0).r2p(fp))
                .set("y", (hh2).r2p(fp))
                .set("fill", cfg.color.resolve(opt.mode).to_css_hex().to_string())
                .set("font-size", cfg.font.size.r2p(fp))
                .set(
                    "font-family",
                    xml_text(&cfg.font.family.join(", "), "title font family", "").into_owned(),
                )
                .set("text-anchor", "middle")
                .set("dominant-baseline", "central");
            if let Some(weight) = &cfg.font.weight {
                title_elem = title_elem.set(
                    "font-weight",
                    xml_text(weight, "title font weight", "").into_owned(),
                )
            }
            decorations.push(title_elem.into());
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
fn make_buttons(opt: &PaintOptions, width: f32, scope: &str) -> element::Group {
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
        names: HashSet::new(),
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
            if let Some(linecap) = &icon.stroke_linecap {
                path.assign(
                    "stroke-linecap",
                    match linecap {
                        LineCap::Round => "round",
                        LineCap::Square => "square",
                        LineCap::Butt => "butt",
                    },
                );
            }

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
fn append_button<N: svg::Node + Clone>(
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
fn append_button_shadow<N: svg::Node>(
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
fn append_button_shape<N: svg::Node + Clone>(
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
    let layers = (cfg.overlay.as_ref()).map_or(&[][..], |overlay| &overlay.resolve(opt.mode).0);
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
        if let Some(ellipse) = blurred_ellipse(layer, bounds, fp, shared, group) {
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

/// Returns a blurred ellipse placed relative to the center of `bounds` `[left, top, right, bottom]`,
/// and appends its filter to `group` unless `shared` says it is there already.
///
/// Returns none for an ellipse that a radius rounded to zero at the precision setting makes invisible.
fn blurred_ellipse(
    cfg: &BlurredEllipse,
    bounds: [f32; 4],
    fp: u8,
    shared: &mut SharedNames,
    group: &mut element::Group,
) -> Option<element::Ellipse> {
    let [left, top, right, bottom] = bounds;
    let geometry = &cfg.ellipse;
    let cx = ((left + right) / 2.0 + f32::from(geometry.cx)).r2p(fp);
    let cy = ((top + bottom) / 2.0 + f32::from(geometry.cy)).r2p(fp);
    let radii = (f32::from(geometry.rx), f32::from(geometry.ry));
    let (rx, ry) = (radii.0.r2p(fp), radii.1.r2p(fp));
    if rx <= 0.0 || ry <= 0.0 {
        log::warn!("leaving out a button overlay ellipse with radii {radii:?} rounded to zero");
        return None;
    }
    let color = cfg.color.to_css_hex().to_string();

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
    names: HashSet<String>,
}

/// Appends `definition` to `group` named by `prefix` and a hash of its content, unless `shared` says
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
    N: svg::Node,
{
    let name = format!(
        "{}{prefix}-{:08x}",
        shared.scope,
        fnv1a(definition.to_string().as_bytes()) as u32
    );
    if shared.names.insert(name.clone()) {
        let mut definition = definition;
        definition.assign("id", id(&name));
        group.append(definition);
    }
    name
}

/// Sets the stroke of a window button.
fn set_button_stroke<N: svg::Node>(opt: &PaintOptions, cfg: &WindowButton, node: &mut N) {
    let fp = opt.drawing.precision; // floating point precision

    if let Some(stroke) = &cfg.stroke {
        node.assign("stroke", stroke.resolve(opt.mode).to_css_hex().to_string());
    }

    if let Some(stroke_width) = cfg.stroke_width {
        node.assign("stroke-width", stroke_width.r2p(fp));
    }
}

/// Collects the font faces used in the SVG representation.
///
/// # Arguments
///
/// * `font` - Font options shared by the document.
/// * `used_font_faces` - A `HashSet` containing the indices of the used font faces.
///
/// # Returns
///
/// A `Result` containing a vector of strings representing the font faces.
pub(crate) fn collect_font_faces(
    font: &super::FontOptions,
    used_font_faces: HashSet<usize>,
) -> Result<Vec<String>> {
    let faces = &font
        .faces
        .iter()
        .enumerate()
        .filter(|(i, _)| used_font_faces.contains(i))
        .map(|(_, face)| styles::FontFace {
            font_family: xml_text(&face.family, "font family", "").into_owned(),
            font_weight: match face.weight {
                FontWeight::Normal => "normal".into(),
                FontWeight::Bold => "bold".into(),
                FontWeight::Fixed(w) => w.to_string(),
                FontWeight::Variable(min, max) => {
                    format!("{min} {max}", min = f32::from(min), max = f32::from(max))
                }
            },
            font_style: face.style.map(|style| match style {
                FontStyle::Normal => "normal".into(),
                FontStyle::Italic => "italic".into(),
                FontStyle::Oblique => "oblique".into(),
            }),
            src_url: xml_text(face.url.as_str(), "font url", "").into_owned(),
            format: face.format.map(|f| f.css()),
        })
        .collect::<Vec<_>>();

    let faces = faces
        .iter()
        .map(|face| {
            face.render()
                .map_err(Into::into)
                .map(|x| x.trim().to_owned())
        })
        .collect::<Result<Vec<_>>>()?;

    Ok(faces)
}

impl Render for SvgRenderer {
    fn render(&self, surface: &Surface, target: &mut dyn std::io::Write) -> Result<()> {
        Self::render(self, surface, target)
    }
}

// ---

/// Rounds a value to the specified precision.
///
/// # Arguments
///
/// * `value` - The value to round.
/// * `precision` - The number of decimal places to round to.
///
/// # Returns
///
/// The rounded value.
fn r2p<T: RoundToPrecision>(value: T, precision: u8) -> T::Output {
    value.r2p(precision)
}

// ---

/// A trait for rounding values to a specified precision.
trait RoundToPrecision {
    type Output;

    /// Rounds the value to the specified precision.
    ///
    /// # Arguments
    ///
    /// * `precision` - The number of decimal places to round to.
    ///
    /// # Returns
    ///
    /// The rounded value.
    fn r2p(&self, precision: u8) -> Self::Output;
}

impl RoundToPrecision for f32 {
    type Output = Self;

    fn r2p(&self, precision: u8) -> Self {
        let k = 10.0f32.powf(precision as f32);
        (self * k).round() / k
    }
}

impl RoundToPrecision for Number {
    type Output = f32;

    fn r2p(&self, precision: u8) -> Self::Output {
        r2p(<f32>::from(*self), precision)
    }
}

impl RoundToPrecision for (f32, f32) {
    type Output = Self;

    fn r2p(&self, precision: u8) -> Self {
        (r2p(self.0, precision), r2p(self.1, precision))
    }
}

impl RoundToPrecision for (f32, f32, f32, f32) {
    type Output = Self;

    fn r2p(&self, precision: u8) -> Self {
        (
            r2p(self.0, precision),
            r2p(self.1, precision),
            r2p(self.2, precision),
            r2p(self.3, precision),
        )
    }
}

impl RoundToPrecision for Padding {
    type Output = Self;

    fn r2p(&self, precision: u8) -> Self {
        Padding {
            left: self.left.r2p(precision).into(),
            right: self.right.r2p(precision).into(),
            top: self.top.r2p(precision).into(),
            bottom: self.bottom.r2p(precision).into(),
        }
    }
}

// ---

/// Determines the font weight and style based on cell attributes.
///
/// # Arguments
///
/// * `attrs` - A reference to the `CellAttributes` struct containing cell attributes.
/// * `opt` - A reference to the `Options` struct containing configuration settings.
///
/// # Returns
///
/// A tuple containing the font weight and style.
fn font_params(attrs: &CellAttributes, opt: &PaintOptions) -> (FontWeight, FontStyle) {
    let weight = match attrs.intensity() {
        Intensity::Normal => opt.font.weights.normal,
        Intensity::Bold => opt.font.weights.bold,
        Intensity::Half => opt.font.weights.faint,
    };

    let style = if attrs.italic() {
        FontStyle::Italic
    } else {
        FontStyle::Normal
    };

    (weight, style)
}

/// Finds a matching font for a given character, weight, and style.
///
/// # Arguments
///
/// * `ch` - The character to find a matching font for.
/// * `weight` - The font weight.
/// * `style` - The font style.
/// * `opt` - A reference to the `Options` struct containing configuration settings.
///
/// # Returns
///
/// An `Option` containing the index of the matching font face, or `None` if no match is found.
fn find_matching_font(
    ch: char,
    weight: FontWeight,
    style: FontStyle,
    opt: &PaintOptions,
) -> Option<usize> {
    for (i, font) in opt.font.faces.iter().enumerate().rev() {
        if match_font_face(font, Some(weight), Some(style), ch) {
            return Some(i);
        }
    }

    for (i, font) in opt.font.faces.iter().enumerate().rev() {
        if match_font_face(font, None, Some(style), ch) {
            return Some(i);
        }
    }

    for (i, font) in opt.font.faces.iter().enumerate().rev() {
        if match_font_face(font, None, None, ch) {
            return Some(i);
        }
    }

    None
}

// ---

/// Subdivides a cell cluster into subclusters based on font parameters.
///
/// # Arguments
///
/// * `line` - A reference to the `Line` struct containing the line of cells.
/// * `cluster` - A reference to the `CellCluster` struct containing the cell cluster.
/// * `opt` - A reference to the `Options` struct containing configuration settings.
///
/// # Returns
///
/// A `Subclusters` iterator for iterating over the subclusters.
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

trait Intersection {
    /// Computes the intersection of two ranges.
    ///
    /// Returns `None` if the ranges do not overlap.
    fn intersection(&self, other: &Self) -> Option<Self>
    where
        Self: Sized;
}

impl<T> Intersection for RangeInclusive<T>
where
    T: Ord + Clone + Copy,
{
    fn intersection(&self, other: &Self) -> Option<Self>
    where
        Self: Sized,
    {
        let start = max(*self.start(), *other.start());
        let end = min(*self.end(), *other.end());

        if start <= end {
            Some(start..=end)
        } else {
            None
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
    fn template(&self, name: &str) -> styles::Theme {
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

        styles::Theme {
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

// ---

/// Matches a font face based on weight, style, and character.
///
/// # Arguments
///
/// * `face` - The font face to match.
/// * `weight` - The font weight.
/// * `style` - The font style.
/// * `ch` - The character to match.
///
/// # Returns
///
/// `true` if the font face matches, `false` otherwise.
fn match_font_face(
    face: &FontFace,
    weight: Option<FontWeight>,
    style: Option<FontStyle>,
    ch: char,
) -> bool {
    if let Some(weight) = weight {
        let target: (u16, u16) = match weight {
            FontWeight::Normal => (400, 400),
            FontWeight::Bold => (600, 600),
            FontWeight::Fixed(w) => (w, w),
            FontWeight::Variable(min, max) => (min, max),
        };
        let target = RangeInclusive::new(target.0, target.1);

        let range = face.weight.range();
        let range = RangeInclusive::new(range.0, range.1);

        if range.intersection(&target).is_none() {
            return false;
        }
    }

    if let Some(style) = style
        && let Some(face_style) = &face.style
        && *face_style != style
    {
        return false;
    }

    face.chars.has_char(ch)
}

/// Converts a font weight to an SVG-compatible string.
///
/// # Arguments
///
/// * `weight` - The font weight.
///
/// # Returns
///
/// The SVG-compatible string representation of the font weight.
fn svg_weight(weight: FontWeight) -> String {
    match weight {
        FontWeight::Normal => "normal".into(),
        FontWeight::Bold => "bold".into(),
        FontWeight::Fixed(w) => w.to_string(),
        FontWeight::Variable(_, max) => max.to_string(),
    }
}

// ---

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

// ---

mod styles {
    // third-party imports
    use askama::Template;

    #[derive(Template)]
    #[template(path = "styles/font-face.css")]
    pub struct FontFace {
        pub font_family: String,
        pub font_weight: String,
        pub font_style: Option<String>,
        pub src_url: String,
        pub format: Option<&'static str>,
    }

    #[derive(Template)]
    #[template(path = "styles/theme.css")]
    pub struct Theme {
        pub name: String,
        pub vars: Vec<(String, String)>,
    }
}

#[cfg(test)]
mod tests;
