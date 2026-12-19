//! Puts the frames of a captured recording together into one CSS-animated SVG.
//!
//! Each frame is rendered with the regular SVG renderer into layers. The layers
//! that frames have in common, such as unchanged text rows and the window, are
//! defined once and referenced, and a `@keyframes` rule per frame shows it only
//! during its share of the timeline.

// std imports
use std::{collections::HashSet, fmt::Write as _};

// third-party imports
use anyhow::{Result, bail};
use indexmap::IndexSet;
use svg::{Document, Node, node::element};

// local imports
use super::{
    Layers, SharedDefinitions, SvgRenderer, WindowLayers, background_opacity, collect_font_faces,
    id, resolve_ids, url,
};
use crate::Convert;
use crate::{
    animation::{Capture, CapturedPlayback, Playback},
    render,
};

// sub-modules
mod artwork;
mod crossfade;

/// Timing of an animation.
pub struct Timing {
    /// How long each frame is shown, in seconds.
    pub durations: Vec<f64>,
    /// Crossfade duration, in seconds.
    pub crossfade: f64,
}

/// Renders captured frames and assembles the animated SVG.
///
/// Each frame is rendered with `options`, in its own colors.
pub fn render(capture: &Capture, timing: &Timing, options: &render::Options) -> Result<String> {
    let playback = CapturedPlayback::new(&capture.frames, &timing.durations, timing.crossfade)?;
    render_playback(&playback, options)
}

/// Renders the captured frames and their resolved playback timing.
pub fn render_playback(
    playback: &CapturedPlayback<'_>,
    options: &render::Options,
) -> Result<String> {
    render_paint_playback(playback, options.clone().into())
}

/// Renders playback with stable painter inputs and each frame’s effective colors.
pub fn render_paint_playback(
    playback: &CapturedPlayback<'_>,
    options: render::PaintOptions,
) -> Result<String> {
    let captured = playback.frames();
    let timing = playback.timing();
    let mut frames = Vec::with_capacity(captured.len());
    let mut used_faces = HashSet::new();
    let crossfade = timing.has_transitions();
    let mut artwork = SharedArtwork::default();
    let mut window = None;
    let background = crossfade.then(|| {
        crossfade::Background::new(
            captured.iter().map(|frame| frame.background.convert()),
            background_opacity(&options.drawing),
        )
    });
    let mut renderer = SvgRenderer::from(options);
    for (index, frame) in captured.iter().enumerate() {
        let screen = frame.screen();
        renderer.apply_screen_colors(screen);
        let class = frame_scope(index);
        let layers = renderer.render_layers(screen.surface, Some(&class), Some(&mut artwork))?;
        used_faces.extend(layers.font_faces.iter().copied());
        // Crossfading frames share one window, so only the first one needs it.
        let frame_window = if crossfade && window.is_some() {
            None
        } else {
            // The window options are fixed and only its background can change,
            // so each background variant gets its own window definitions.
            let ids = format!(
                "anim-window-{}-",
                renderer
                    .bg()
                    .to_css_hex()
                    .to_string()
                    .trim_start_matches('#')
            );
            renderer.render_window(layers.screen.size(), &ids)
        };
        frames.push(artwork.frame(layers, frame_window, crossfade, &mut window));
    }

    let faces = collect_font_faces(&renderer.options.font, used_faces)?;
    let mut definitions = artwork.finish();
    artwork::share_paths(&mut frames, &mut definitions);
    let document = assemble(frames, timing, &faces, definitions, window, background)?;
    Ok(resolve_ids(&document))
}

/// A frame rendered into a document of its own.
#[cfg_attr(test, derive(Clone))]
struct RenderedSvg {
    document: Document,
    size: (f32, f32),
}

impl RenderedSvg {
    fn into_document(self) -> Document {
        self.document
            .set("width", self.size.0)
            .set("height", self.size.1)
    }
}

/// Id of the clip path of the terminal area inside a window shared by crossfading frames.
const WINDOW_INTERIOR: &str = "anim-window-interior";

/// Window layers painted once below and above the crossfading frames.
struct AnimationWindow {
    size: (f32, f32),
    transform: String,
    backdrop: element::Use,
    border: element::Use,
    terminal_top: f32,
}

impl AnimationWindow {
    /// Opens the static window and its clipped terminal area.
    fn open(&self) -> String {
        format!(
            "<g transform=\"{}\">{}<g clip-path=\"{}\">",
            self.transform,
            self.backdrop,
            url(WINDOW_INTERIOR)
        )
    }

    /// Closes the terminal area and paints the border above it.
    fn close(&self) -> String {
        format!("</g>{}</g>", self.border)
    }
}

/// SVG groups shared by the frames of one animation.
#[derive(Default)]
struct SharedArtwork {
    groups: IndexSet<String>,
    definitions: element::Definitions,
}

impl SharedDefinitions for SharedArtwork {
    fn share(&mut self, group: element::Group) -> element::Use {
        let (index, inserted) = self.groups.insert_full(group.to_string());
        let id = id(&format!("a{index:x}"));
        if inserted {
            self.definitions.append(group.set("id", id.as_str()));
        }
        element::Use::new().set("href", format!("#{id}"))
    }
}

impl SharedArtwork {
    /// Puts the layers of one frame together, sharing its window with the other frames.
    ///
    /// When frames crossfade, the window is painted once, around all of them, and
    /// each frame is only the screen. Only the first of them is given the window.
    fn frame(
        &mut self,
        layers: Layers,
        window: Option<WindowLayers>,
        crossfade: bool,
        shared_window: &mut Option<AnimationWindow>,
    ) -> RenderedSvg {
        let (size, top) = match (&window, &*shared_window) {
            (Some(window), _) => (window.size, Some(window.terminal_top)),
            (None, Some(shared)) => (shared.size, Some(shared.terminal_top)),
            (None, None) => (layers.screen.size(), None),
        };
        let screen = layers.screen.into_svg(top.is_none() && !crossfade, top);
        let mut document = match window {
            None => screen,
            Some(window) if crossfade => {
                *shared_window = Some(self.crossfade_window(window));
                screen
            }
            Some(window) => Document::new().add(
                element::Group::new()
                    .add(self.share(window.underlay(element::Group::new())))
                    .add(screen)
                    .add(self.share(window.overlay(element::Group::new())))
                    .set("transform", window.transform),
            ),
        };
        if !layers.style.is_empty() {
            document = document.add(element::Style::new(layers.style));
        }
        RenderedSvg { document, size }
    }

    /// Defines the window painted once around crossfading frames.
    ///
    /// Each frame paints its own background below its terminal, so the window background
    /// is kept to the title bar, and the divider straddling the terminal's top edge is
    /// painted above the frames.
    fn crossfade_window(&mut self, mut window: WindowLayers) -> AnimationWindow {
        let divider = window.divider.take();
        window.background = window
            .background
            .clone()
            .set("clip-path", window.header_clip.as_str());
        let backdrop = self.share(window.underlay(element::Group::new()));
        let mut border = element::Group::new();
        if let Some(divider) = divider {
            border = border.add(divider);
        }
        let border = self.share(window.overlay(border));
        self.definitions.append(
            element::ClipPath::new()
                .set("id", id(WINDOW_INTERIOR))
                .add(window.shape.clone()),
        );
        AnimationWindow {
            size: window.size,
            transform: window.transform,
            backdrop,
            border,
            terminal_top: window.terminal_top,
        }
    }

    /// Returns the shared definitions, if there are any.
    fn finish(self) -> Option<element::Definitions> {
        (!self.groups.is_empty()).then_some(self.definitions)
    }
}

/// Combines rendered per-frame SVG documents into a single CSS-animated SVG.
///
/// Frames are stacked at the same origin. A `@keyframes` rule per frame shows
/// it only during its share of the timeline, paced by playback. The last
/// frame is shown as a static image when reduced motion is requested.
fn assemble(
    frames: Vec<RenderedSvg>,
    playback: &Playback,
    faces: &[String],
    definitions: Option<element::Definitions>,
    window: Option<AnimationWindow>,
    background: Option<crossfade::Background>,
) -> Result<String> {
    let (width, height) = frames[0].size;
    let total = playback.total();
    let percent = |seconds| seconds / total * 100.0;
    let mut bounds = Vec::with_capacity(frames.len());
    for end in playback.bounds() {
        let percent = percent(*end);
        if percent <= bounds.last().copied().unwrap_or(0.0) {
            bail!("frame timing exceeds animation precision");
        }
        bounds.push(percent);
    }

    let crossfade = playback.transitions(percent).map(|transitions| {
        crossfade::Timeline::new(&bounds, transitions.ends, transitions.loop_start)
    });
    let timing = if crossfade.is_some() {
        "linear"
    } else {
        "steps(1,end)"
    };

    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">"
    );
    if !faces.is_empty() {
        let _ = writeln!(out, "{}", element::Style::new(faces.join("\n")));
    }
    // The names get the document's prefix, so that animations inlined into one page keep their own
    // styles and timelines.
    let frame_class = id("frame");
    let crossfade_class = id("crossfade");
    out.push_str("<style>\n");
    let _ = writeln!(
        out,
        ".{frame_class}{{opacity:0;visibility:hidden;pointer-events:none}}"
    );
    if crossfade.is_some() {
        let _ = writeln!(
            out,
            ".{crossfade_class}{{isolation:isolate}}.{crossfade_class}>.{frame_class}{{mix-blend-mode:plus-lighter}}"
        );
    }
    for (index, end) in bounds.iter().enumerate() {
        let start = if index == 0 { 0.0 } else { bounds[index - 1] };
        let _ = writeln!(
            out,
            "@keyframes {} {{ {} }}",
            keyframes_name(index),
            match &crossfade {
                Some(timeline) => timeline.keyframes(index),
                None => keyframes(index, frames.len(), start, *end),
            }
        );
    }
    let _ = writeln!(
        out,
        "@media (prefers-reduced-motion: reduce){{.{frame_class}{{animation:none !important;visibility:hidden;pointer-events:none}}.{frame_class}:last-of-type{{opacity:1;visibility:visible;pointer-events:auto}}}}"
    );
    out.push_str("</style>\n");

    if let Some(definitions) = definitions {
        let _ = writeln!(out, "{definitions}");
    }

    if let Some(window) = &window {
        let _ = writeln!(out, "{}", window.open());
    }
    let top = window.as_ref().map_or(0.0, |window| window.terminal_top);
    if let Some(rectangle) = background
        .as_ref()
        .and_then(|background| background.shared(top))
    {
        let _ = writeln!(out, "{rectangle}");
    }
    if crossfade.is_some() {
        let _ = writeln!(out, "<g class=\"{crossfade_class}\">");
    }
    for (index, frame) in frames.into_iter().enumerate() {
        let scope = frame_scope(index);
        let _ = writeln!(
            out,
            "<g class=\"{frame_class} {scope}\" style=\"animation:{} {total}s {timing} infinite\">",
            keyframes_name(index),
        );
        if let Some(rectangle) = background
            .as_ref()
            .and_then(|background| background.frame(index, top))
        {
            let _ = writeln!(out, "{rectangle}");
        }
        let document = if window.is_some() {
            frame.document
        } else {
            frame.into_document()
        };
        let _ = writeln!(out, "{document}\n</g>");
    }
    if crossfade.is_some() {
        out.push_str("</g>\n");
    }
    if let Some(window) = window {
        let _ = writeln!(out, "{}", window.close());
    }
    out.push_str("</svg>\n");
    Ok(out)
}

fn keyframes(index: usize, count: usize, start: f64, end: f64) -> String {
    use crossfade::{HIDDEN, VISIBLE};
    match (index == 0, index + 1 == count) {
        (true, true) => format!("0%,100% {{ {VISIBLE} }}"),
        (true, false) => format!("0%,{end}% {{ {VISIBLE} }} {end}%,100% {{ {HIDDEN} }}"),
        (false, true) => {
            format!("0%,{start}% {{ {HIDDEN} }} {start}%,100% {{ {VISIBLE} }}")
        }
        (false, false) => format!(
            "0%,{start}% {{ {HIDDEN} }} {start}%,{end}% {{ {VISIBLE} }} {end}%,100% {{ {HIDDEN} }}"
        ),
    }
}

/// Returns the class of the frame with the given index.
fn frame_scope(index: usize) -> String {
    id(&format!("anim-frame-{index}"))
}

/// Returns the name of the keyframes of the frame with the given index.
fn keyframes_name(index: usize) -> String {
    id(&format!("f{index}"))
}

#[cfg(test)]
mod tests;
