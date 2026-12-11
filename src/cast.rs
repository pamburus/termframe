//! Asciicast parsing and animated SVG assembly.
//!
//! A recording is replayed by the caller into a [`Terminal`](crate::term::Terminal);
//! each captured screen is rendered with the regular SVG renderer and the
//! resulting documents are combined here into a single CSS-animated SVG.

use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
    path::Path,
    rc::Rc,
    time::Duration,
};

use anyhow::{Context, Result, bail};
use itertools::Itertools;
use termwiz::{color::SrgbaTuple, surface::Surface};

use termframe::Convert;

use crate::{
    config::{Settings, mode::Mode, winstyle::Window},
    render::{
        self, FontOptions,
        svg::{SvgRenderer, id},
    },
    term::{self, Terminal},
    theme::Theme,
};

mod artwork;
mod crossfade;
mod format;
mod recorder;
pub use format::parse;
pub(crate) use recorder::{Recorded, record};

/// How long the final frame is held, in seconds, before the animation loops.
pub const FINAL_FRAME_SECS: f64 = 1.0;

/// Maximum supported terminal grid size, in cells.
///
/// The pinned termwiz surface eagerly allocates the whole grid. This budget
/// supports a 2000x1000 or 1000x2000 terminal (about eight times the largest
/// default auto-size of 240x1024) while rejecting headers that would allocate
/// hundreds of megabytes for a recording that may be empty.
pub const MAX_TERMINAL_CELLS: usize = 2_000_000;

/// Aggregate budget for retained terminal grids.
const MAX_CAPTURED_CELLS: usize = 8_000_000;

/// Roundoff allowed at a sampling boundary, in units of the timestamp's precision.
///
/// Converting a timestamp to sample ticks takes a subtraction and a product, so an
/// event exactly on a boundary can land a few units in the last place past it.
const SAMPLE_TICK_ROUNDOFF: f64 = 8.0 * f64::EPSILON;

/// One output event from an asciicast recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// Time since the start of the recording, in seconds.
    pub time: f64,
    /// Text written to the terminal, including escape sequences.
    pub data: String,
}

/// A parsed asciicast recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    /// Terminal width in columns from the recording header.
    pub width: u16,
    /// Terminal height in rows from the recording header.
    pub height: u16,
    /// Output events in recording order.
    pub events: Vec<Event>,
}

/// Parses an asciicast recording from a file or stdin when the path is `-`.
pub fn parse_file(path: &Path) -> Result<Recording> {
    if path == Path::new("-") {
        return parse(std::io::stdin().lock()).context("error reading cast from stdin");
    }
    let file =
        std::fs::File::open(path).with_context(|| format!("error opening {}", path.display()))?;
    parse(std::io::BufReader::new(file))
        .with_context(|| format!("error reading {}", path.display()))
}

/// Saves an asciicast to a new file, readable only by the user, in the temporary directory.
pub fn save_cast(cast: &[u8]) -> Result<std::path::PathBuf> {
    use std::io::Write;

    let mut file = tempfile::Builder::new()
        .prefix("termframe-recording-")
        .suffix(".cast")
        .tempfile()?;
    file.write_all(cast)?;
    Ok(file.keep()?.1)
}

fn validate_grid(width: u16, height: u16) -> Result<()> {
    anyhow::ensure!(
        width > 0 && height > 0,
        "cast terminal dimensions must be positive"
    );
    let cells = usize::from(width)
        .checked_mul(usize::from(height))
        .context("cast header dimensions overflow")?;
    if cells > MAX_TERMINAL_CELLS {
        bail!("cast header requests {cells} cells; the maximum supported is {MAX_TERMINAL_CELLS}");
    }
    Ok(())
}

/// Returns the file name to use as the default window title.
pub fn default_title(path: &Path) -> Option<String> {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
}

/// One captured frame.
pub struct Frame {
    /// Timestamp of the frame, in seconds.
    pub time: f64,
    /// Screen contents at the frame.
    pub screen: Surface,
    /// Terminal foreground color at the frame.
    pub foreground: SrgbaTuple,
    /// Terminal background color at the frame.
    pub background: SrgbaTuple,
}

/// Frames captured from a recording.
pub struct Capture {
    /// Captured frames in recording order.
    pub frames: Vec<Frame>,
}

/// Options for replaying a recording.
pub struct CaptureOptions<'a> {
    /// Initial terminal background color.
    pub background: SrgbaTuple,
    /// Initial terminal foreground color.
    pub foreground: SrgbaTuple,
    /// Environment passed to the terminal.
    pub env: &'a HashMap<String, String>,
    /// Screen samples per second.
    pub fps: f64,
    /// Recording timestamp where playback starts.
    pub start_at: f64,
}

/// Options for rendering captured frames.
pub struct RenderOptions {
    /// Application settings.
    pub settings: Rc<Settings>,
    /// Resolved theme.
    pub theme: Rc<Theme>,
    /// Window style.
    pub window: Window,
    /// Appearance mode.
    pub mode: Mode,
    /// Window title.
    pub title: Option<String>,
    /// Maximum time a frame is shown.
    pub max_idle: Duration,
    /// Crossfade duration in seconds, derived from the sampling interval.
    pub crossfade: f64,
}

impl<'a> CaptureOptions<'a> {
    /// Creates capture options from a resolved theme.
    pub fn new(theme: &Theme, env: &'a HashMap<String, String>, fps: f64, start_at: f64) -> Self {
        Self {
            background: theme.bg.convert(),
            foreground: theme.fg.convert(),
            env,
            fps,
            start_at,
        }
    }
}

/// Replays every event and samples the resulting screen at regular intervals.
///
/// Only the last event before each sample can change its screen. Consecutive
/// identical samples share a frame, and the final screen is always retained.
fn capture(
    terminal: &mut Terminal,
    recording: &Recording,
    fps: f64,
    start: f64,
    cell_budget: usize,
) -> Result<Capture> {
    let sample_time = |time: f64| {
        if time <= start {
            return start;
        }
        let ticks = (time - start) * fps;
        let nearest = ticks.round();
        let tick = if (ticks - nearest).abs() <= time * fps * SAMPLE_TICK_ROUNDOFF {
            nearest
        } else {
            ticks.ceil()
        }
        .max(1.0);
        let sample = start + tick / fps;
        if sample.is_finite() { sample } else { time }
    };
    let snapshot = |screen: &Surface, foreground, background, time| Frame {
        time,
        screen: screen.clone(),
        foreground,
        background,
    };
    let max_frames = cell_budget / (usize::from(recording.width) * usize::from(recording.height));
    let mut frames: Vec<Frame> = Vec::new();
    if recording
        .events
        .first()
        .is_none_or(|event| event.time > start)
    {
        frames.push(snapshot(
            terminal.surface(),
            terminal.foreground(),
            terminal.background(),
            start,
        ));
    }
    let mut time = start;
    terminal.replay(
        recording.events.iter().map(|event| event.data.as_str()),
        |index| {
            // Preserve replay order even if timestamps in the recording go backward.
            time = time.max(sample_time(recording.events[index].time));
            if recording
                .events
                .get(index + 1)
                .is_some_and(|next| sample_time(next.time) <= time)
            {
                return None;
            }
            Some(time)
        },
        |time, screen, foreground, background| {
            if frames.last().is_some_and(|last| {
                last.foreground == foreground
                    && last.background == background
                    && same_screen(&last.screen, screen)
            }) {
                return Ok(());
            }
            anyhow::ensure!(frames.len() < max_frames,
                "recording exceeds the capture memory budget; lower --fps, advance --start-at, or use a smaller terminal");
            frames.push(snapshot(screen, foreground, background, time));
            Ok(())
        },
    )?;

    Ok(Capture { frames })
}

/// Replays a recording into a terminal and captures its frames.
pub fn capture_recording(recording: &Recording, options: &CaptureOptions<'_>) -> Result<Capture> {
    validate_grid(recording.width, recording.height)?;
    let mut terminal = Terminal::new(term::Options {
        cols: Some(recording.width),
        rows: Some(recording.height),
        background: Some(options.background),
        foreground: Some(options.foreground),
        env: options.env.clone(),
    });
    capture(
        &mut terminal,
        recording,
        options.fps,
        options.start_at,
        MAX_CAPTURED_CELLS,
    )
}

/// Renders captured frames and assembles the animated SVG.
pub fn render_capture(
    capture: &Capture,
    options: &RenderOptions,
    font: FontOptions,
) -> Result<String> {
    let times: Vec<f64> = capture.frames.iter().map(|frame| frame.time).collect();
    let durations = frame_durations(&times, options.max_idle);

    let mut frames = Vec::with_capacity(capture.frames.len());
    let mut used_faces = HashSet::new();
    let crossfade = options.crossfade > 0.0 && capture.frames.len() > 1;
    let mut artwork = render::svg::SharedArtwork::new(crossfade);
    let background = crossfade.then(|| {
        crossfade::Background::new(
            capture
                .frames
                .iter()
                .map(|frame| frame.background.convert()),
            render::svg::background_opacity(&options.settings),
        )
    });
    for (index, frame) in capture.frames.iter().enumerate() {
        let renderer = SvgRenderer::new(render::Options {
            settings: options.settings.clone(),
            font: font.clone(),
            theme: options.theme.clone(),
            window: options.window.clone(),
            title: options.title.clone(),
            mode: options.mode,
            background: Some(frame.background.convert()),
            foreground: Some(frame.foreground.convert()),
        });
        let scope = frame_scope(index);
        frames.push(
            renderer.render_frame(&frame.screen, Some((&scope, &mut used_faces, &mut artwork)))?,
        );
    }

    let faces = render::svg::collect_font_faces(&font, used_faces)?;
    let (mut definitions, window) = artwork.finish();
    artwork::share_paths(&mut frames, &mut definitions);
    let document = assemble(
        frames,
        &durations,
        &faces,
        definitions,
        options.crossfade,
        window,
        background,
    )?;
    Ok(render::svg::resolve_ids(&document))
}

/// Returns the characters used by all captured frames.
pub fn capture_chars(capture: &Capture) -> String {
    capture
        .frames
        .iter()
        .map(|frame| frame.screen.screen_chars_to_string())
        .collect()
}

/// Captures and renders a recording, preparing fonts from all frames.
pub fn render_recording<F>(
    recording: &Recording,
    options: &RenderOptions,
    fps: f64,
    start_at: f64,
    font: F,
) -> Result<String>
where
    F: FnOnce(&Capture) -> Result<FontOptions>,
{
    let capture_options = CaptureOptions::new(&options.theme, &options.settings.env, fps, start_at);
    let capture = capture_recording(recording, &capture_options)?;
    let font = font(&capture)?;
    render_capture(&capture, options, font)
}

/// Computes how long each captured frame stays on screen.
///
/// Frames are paced by their recorded timestamps. Pauses longer than
/// `max_idle` are shortened. The final hold is also clamped.
pub fn frame_durations(times: &[f64], max_idle: Duration) -> Vec<f64> {
    let max_idle = max_idle.as_secs_f64();
    times
        .iter()
        .enumerate()
        .map(|(index, time)| {
            let duration = match times.get(index + 1) {
                Some(next) => next - time,
                None => FINAL_FRAME_SECS,
            };
            duration.min(max_idle)
        })
        .collect()
}

/// Combines rendered per-frame SVG documents into a single CSS-animated SVG.
///
/// Frames are stacked at the same origin. A `@keyframes` rule per frame shows
/// it only during its share of the timeline, paced by `durations`. The last
/// frame is shown as a static image when reduced motion is requested.
fn assemble(
    frames: Vec<render::svg::RenderedSvg>,
    durations: &[f64],
    faces: &[String],
    definitions: Option<svg::node::element::Definitions>,
    overlap: f64,
    window: Option<render::svg::AnimationWindow>,
    background: Option<crossfade::Background>,
) -> Result<String> {
    if frames.is_empty() {
        bail!("no frames to assemble");
    }
    if durations
        .iter()
        .any(|duration| !duration.is_finite() || *duration <= 0.0)
    {
        bail!("frame durations must be finite and greater than zero");
    }

    let (width, height) = frames[0].size;
    let total: f64 = durations.iter().sum();
    if !total.is_finite() || total <= 0.0 {
        bail!("recording has no measurable duration");
    }

    let mut cumulative = 0.0;
    let mut bounds = Vec::with_capacity(frames.len());
    for duration in durations {
        cumulative += duration;
        let percent = cumulative / total * 100.0;
        if percent <= bounds.last().copied().unwrap_or(0.0) {
            bail!("frame timing exceeds animation precision");
        }
        bounds.push(percent);
    }

    let crossfade = crossfade::Timeline::new(&bounds, total, overlap);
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
        let _ = writeln!(out, "{}", svg::node::element::Style::new(faces.join("\n")));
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
    let top = window
        .as_ref()
        .map_or(0.0, render::svg::AnimationWindow::terminal_top);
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
    id(&format!("cast-frame-{index}"))
}

/// Returns the name of the keyframes of the frame with the given index.
fn keyframes_name(index: usize) -> String {
    id(&format!("f{index}"))
}

/// Compares visible cells independently of the surface change sequence.
fn same_screen(left: &Surface, right: &Surface) -> bool {
    left.dimensions() == right.dimensions()
        && left
            .screen_lines()
            .iter()
            .zip(right.screen_lines())
            .all(|(a, b)| {
                a.visible_cells()
                    .zip_longest(b.visible_cells())
                    .all(|pair| {
                        pair.both().is_some_and(|(x, y)| {
                            x.cell_index() == y.cell_index() && x.same_contents(&y)
                        })
                    })
            })
}

#[cfg(test)]
mod tests;
