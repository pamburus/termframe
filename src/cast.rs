//! Asciicast (asciinema v2) parsing and animated SVG assembly.
//!
//! A recording is replayed by the caller into a [`Terminal`](crate::term::Terminal);
//! each captured screen is rendered with the regular SVG renderer and the
//! resulting documents are combined here into a single CSS-animated SVG.

use std::{collections::HashMap, fmt::Write as _, io::BufRead, path::Path, rc::Rc, time::Duration};

use anyhow::{Context, Result, bail};
use serde_json::Value;
use termwiz::{color::SrgbaTuple, surface::Surface};

use termframe::Convert;

use crate::{
    config::{Settings, mode::Mode, winstyle::Window},
    render::{self, FontOptions, svg::SvgRenderer},
    term::{self, Terminal},
    theme::Theme,
};

/// Shortest time a frame is shown, in seconds.
pub const MIN_FRAME_SECS: f64 = 0.05;

/// How long the final frame is held, in seconds, before the animation loops.
pub const FINAL_FRAME_SECS: f64 = 1.0;

/// Maximum supported terminal grid size, in cells.
///
/// The pinned termwiz surface eagerly allocates the whole grid. This budget
/// supports a 2000x1000 or 1000x2000 terminal (about eight times the largest
/// default auto-size of 240x1024) while rejecting headers that would allocate
/// hundreds of megabytes for a recording that may be empty.
pub const MAX_TERMINAL_CELLS: usize = 2_000_000;

/// Tolerance for comparing recorded timestamps with the frame interval.
///
/// Timestamps are decimal values parsed into binary64, so an exact 80 ms gap can
/// be represented as slightly less than 80 ms. One nanosecond is far below the
/// recording precision and does not coalesce genuinely shorter pauses.
const TIMESTAMP_EPSILON: f64 = 1e-9;

/// One output event from an asciicast recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// Time since the start of the recording, in seconds.
    pub time: f64,
    /// Bytes written to the terminal.
    pub data: Vec<u8>,
}

/// A parsed asciicast v2 recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    /// Terminal width in columns from the recording header.
    pub width: u16,
    /// Terminal height in rows from the recording header.
    pub height: u16,
    /// Output events in recording order.
    pub events: Vec<Event>,
}

/// Parses an asciicast v2 recording from a file.
pub fn parse_file(path: &Path) -> Result<Recording> {
    let file =
        std::fs::File::open(path).with_context(|| format!("error opening {}", path.display()))?;
    parse(std::io::BufReader::new(file))
        .with_context(|| format!("error reading {}", path.display()))
}

/// Parses an asciicast v2 recording.
///
/// Input (`"i"`), marker (`"m"`) and resize (`"r"`) events are ignored; only
/// output (`"o"`) events affect the rendered screen. The asciicast v3 format,
/// which stores the header differently, is not supported.
pub fn parse(reader: impl BufRead) -> Result<Recording> {
    let mut lines = reader.lines();

    let header_line = lines.next().context("empty cast file")??;
    let header: Value = serde_json::from_str(&header_line).context("invalid cast header")?;

    let version = header
        .get("version")
        .and_then(Value::as_u64)
        .context("cast header missing version")?;
    if version != 2 {
        bail!("unsupported asciicast version {version}; only v2 is supported");
    }

    let width = dimension(&header, "width")?;
    let height = dimension(&header, "height")?;
    validate_grid(width, height)?;

    let mut events = Vec::new();
    for (index, line) in lines.enumerate() {
        let line = line.with_context(|| format!("error reading cast event #{}", index + 2))?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: Value = serde_json::from_str(line)
            .with_context(|| format!("invalid cast event on line {}", index + 2))?;
        let fields = value
            .as_array()
            .with_context(|| format!("cast event on line {} is not an array", index + 2))?;
        let time = fields
            .first()
            .and_then(Value::as_f64)
            .with_context(|| format!("cast event on line {} has no time", index + 2))?;
        if !time.is_finite() || time < 0.0 {
            bail!(
                "cast event on line {} has an invalid time: {time}",
                index + 2
            );
        }
        if fields.get(1).and_then(Value::as_str) == Some("o") {
            let data = fields.get(2).and_then(Value::as_str).with_context(|| {
                format!("cast output event on line {} has no string data", index + 2)
            })?;
            events.push(Event {
                time,
                data: data.as_bytes().to_vec(),
            });
        }
    }

    Ok(Recording {
        width,
        height,
        events,
    })
}

fn validate_grid(width: u16, height: u16) -> Result<()> {
    let cells = usize::from(width)
        .checked_mul(usize::from(height))
        .context("cast header dimensions overflow")?;
    if cells > MAX_TERMINAL_CELLS {
        bail!("cast header requests {cells} cells; the maximum supported is {MAX_TERMINAL_CELLS}");
    }
    Ok(())
}

fn dimension(header: &Value, name: &str) -> Result<u16> {
    let value = header
        .get(name)
        .and_then(Value::as_u64)
        .with_context(|| format!("cast header missing {name}"))?;
    let value = u16::try_from(value)
        .with_context(|| format!("cast header {name} is out of range: {value}"))?;
    if value == 0 {
        bail!("cast header {name} must be greater than zero");
    }
    Ok(value)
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
    /// Minimum pause that marks a stable screen.
    pub interval: Duration,
    /// Number of leading frames to skip.
    pub skip: usize,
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
}

impl<'a> CaptureOptions<'a> {
    /// Creates capture options from a resolved theme.
    pub fn new(
        theme: &Theme,
        env: &'a HashMap<String, String>,
        interval: Duration,
        skip: usize,
    ) -> Self {
        Self {
            background: theme.bg.convert(),
            foreground: theme.fg.convert(),
            env,
            interval,
            skip,
        }
    }
}

impl RenderOptions {
    /// Creates rendering options without the font, which is prepared after capture.
    pub fn new(
        settings: Rc<Settings>,
        theme: Rc<Theme>,
        window: Window,
        mode: Mode,
        title: Option<String>,
        max_idle: Duration,
    ) -> Self {
        Self {
            settings,
            theme,
            window,
            mode,
            title,
            max_idle,
        }
    }
}

/// Replays a recording into `terminal` and captures one screen per stable pause.
///
/// A screen is stable when the recording pauses for at least `interval`, so
/// progressive output coalesces into one frame. Screens that do not change the
/// rendered output are skipped, and the final screen is always captured.
/// `skip` leading frames are dropped, but at least one frame is kept.
pub fn capture(
    terminal: &mut Terminal,
    recording: &Recording,
    interval: Duration,
    skip: usize,
) -> Result<Capture> {
    let interval_secs = interval.as_secs_f64().max(0.001);
    let mut frames = Vec::new();
    let mut last_fingerprint: Option<String> = None;

    let fingerprint_now = |terminal: &Terminal| {
        fingerprint(
            terminal.surface(),
            terminal.foreground(),
            terminal.background(),
        )
    };

    for (index, event) in recording.events.iter().enumerate() {
        terminal.feed(std::io::Cursor::new(&event.data[..]), std::io::sink())?;
        let next = recording
            .events
            .get(index + 1)
            .map(|event| event.time)
            .unwrap_or(event.time + interval_secs);
        if next - event.time + TIMESTAMP_EPSILON < interval_secs {
            continue;
        }
        let fingerprint = fingerprint_now(terminal);
        if last_fingerprint.as_deref() != Some(fingerprint.as_str()) {
            frames.push(Frame {
                time: event.time,
                screen: terminal.surface().clone(),
                foreground: terminal.foreground(),
                background: terminal.background(),
            });
            last_fingerprint = Some(fingerprint);
        }
    }

    // Always keep the final screen state.
    let final_fingerprint = fingerprint_now(terminal);
    if last_fingerprint.as_deref() != Some(final_fingerprint.as_str()) {
        frames.push(Frame {
            time: recording
                .events
                .last()
                .map(|event| event.time)
                .unwrap_or(0.0),
            screen: terminal.surface().clone(),
            foreground: terminal.foreground(),
            background: terminal.background(),
        });
    }
    let skip = skip.min(frames.len().saturating_sub(1));
    if skip > 0 {
        frames.drain(..skip);
    }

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
    capture(&mut terminal, recording, options.interval, options.skip)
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
    for frame in &capture.frames {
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
        let mut frame_svg = Vec::new();
        renderer.render(&frame.screen, &mut frame_svg)?;
        frames.push(String::from_utf8(frame_svg)?);
    }

    assemble(&frames, &durations)
}

/// Returns the characters used by all captured frames.
pub fn capture_chars(capture: &Capture) -> String {
    capture
        .frames
        .iter()
        .map(|frame| frame.screen.screen_chars_to_string())
        .collect()
}

/// Parses, captures and renders a recording, preparing fonts from all frames.
#[allow(clippy::too_many_arguments)]
pub fn render_path<F>(
    path: &Path,
    settings: &Rc<Settings>,
    theme: Rc<Theme>,
    window: Window,
    mode: Mode,
    title: Option<String>,
    frame_interval: Duration,
    max_idle: Duration,
    skip: usize,
    font: F,
) -> Result<String>
where
    F: FnOnce(&Capture) -> Result<FontOptions>,
{
    let capture_options = CaptureOptions::new(theme.as_ref(), &settings.env, frame_interval, skip);
    let render_options = RenderOptions::new(settings.clone(), theme, window, mode, title, max_idle);
    let recording = parse_file(path)?;
    let capture = capture_recording(&recording, &capture_options)?;
    let font = font(&capture)?;
    render_capture(&capture, &render_options, font)
}

/// Computes how long each captured frame stays on screen.
///
/// Frames are paced by their recorded timestamps. Pauses longer than
/// `max_idle` are shortened, and a frame is always shown for at least
/// [`MIN_FRAME_SECS`]. The final frame holds for [`FINAL_FRAME_SECS`].
pub fn frame_durations(times: &[f64], max_idle: Duration) -> Vec<f64> {
    let max_idle = max_idle.as_secs_f64().max(MIN_FRAME_SECS);
    times
        .iter()
        .enumerate()
        .map(|(index, time)| {
            let duration = match times.get(index + 1) {
                Some(next) => next - time,
                None => FINAL_FRAME_SECS,
            };
            duration.clamp(MIN_FRAME_SECS, max_idle)
        })
        .collect()
}

/// Combines rendered per-frame SVG documents into a single CSS-animated SVG.
///
/// Frames are stacked at the same origin. A `@keyframes` rule per frame shows
/// it only during its share of the timeline, paced by `durations`. The last
/// frame is shown as a static image when reduced motion is requested.
pub fn assemble(frames: &[String], durations: &[f64]) -> Result<String> {
    if frames.is_empty() {
        bail!("no frames to assemble");
    }
    if frames.len() != durations.len() {
        bail!(
            "frame count ({}) does not match duration count ({})",
            frames.len(),
            durations.len()
        );
    }
    if durations
        .iter()
        .any(|duration| !duration.is_finite() || *duration <= 0.0)
    {
        bail!("frame durations must be finite and greater than zero");
    }

    let (width, height) = extract_size(&frames[0])?;
    let total: f64 = durations.iter().sum();
    if !total.is_finite() || total <= 0.0 {
        bail!("recording has no measurable duration");
    }

    let mut cumulative = 0.0;
    let mut bounds = Vec::with_capacity(frames.len());
    for duration in durations {
        cumulative += duration;
        bounds.push(cumulative / total * 100.0);
    }
    if let Some(last) = bounds.last_mut() {
        *last = 100.0;
    }

    let mut out = String::with_capacity(frames.iter().map(String::len).sum::<usize>() + 4096);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\">"
    );
    out.push_str("<style>\n");
    out.push_str(".frame{opacity:0;visibility:hidden;pointer-events:none}\n");
    for (index, end) in bounds.iter().enumerate() {
        let start = if index == 0 { 0.0 } else { bounds[index - 1] };
        let start = number(start);
        let end = number(*end);
        let _ = writeln!(
            out,
            "@keyframes f{index} {{ {} }}",
            keyframes(index, frames.len(), &start, &end)
        );
    }
    out.push_str(
        "@media (prefers-reduced-motion: reduce){.frame{animation:none !important;visibility:hidden;pointer-events:none}.frame:last-of-type{opacity:1;visibility:visible;pointer-events:auto}}\n",
    );
    out.push_str("</style>\n");

    for (index, frame) in frames.iter().enumerate() {
        let _ = writeln!(
            out,
            "<g class=\"frame cast-frame-{index}\" style=\"animation:f{index} {}s steps(1,end) infinite\">",
            number(total)
        );
        out.push_str(&scope_palette(&namespace_ids(frame, index), index));
        out.push_str("\n</g>\n");
    }
    out.push_str("</svg>\n");
    Ok(out)
}

fn keyframes(index: usize, count: usize, start: &str, end: &str) -> String {
    const VISIBLE: &str = "opacity: 1; visibility: visible; pointer-events: auto";
    const HIDDEN: &str = "opacity: 0; visibility: hidden; pointer-events: none";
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

/// Formats a number compactly while keeping enough precision for keyframes.
fn number(value: f64) -> String {
    let mut value = format!("{value:.6}");
    while value.ends_with('0') {
        value.pop();
    }
    if value.ends_with('.') {
        value.pop();
    }
    value
}

/// Extracts the outer `width` and `height` attributes from a rendered frame.
fn extract_size(svg: &str) -> Result<(f64, f64)> {
    let tag_end = svg.find('>').context("invalid frame SVG")?;
    let tag = &svg[..tag_end];
    let width = capture_number(tag, "width").context("frame SVG missing width")?;
    let height = capture_number(tag, "height").context("frame SVG missing height")?;
    Ok((width, height))
}

fn capture_number(tag: &str, attribute: &str) -> Option<f64> {
    let needle = format!(" {attribute}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    tag[start..end].parse().ok()
}

/// Returns the end offset of a start tag, respecting quoted attribute values.
fn find_tag_end(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut index = 1;
    let mut quote = 0u8;
    while index < bytes.len() {
        let byte = bytes[index];
        if quote != 0 {
            if byte == quote {
                quote = 0;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = byte;
        } else if byte == b'>' {
            return Some(index + 1);
        }
        index += 1;
    }
    None
}

/// Prefixes element IDs and internal references in a frame.
///
/// The renderer emits IDs such as `shadow` and `header` for the window chrome.
/// Repeating them once per frame would make the combined document invalid and
/// make `url(#...)` references ambiguous. Only attribute values are rewritten;
/// text nodes, titles and terminal output are left untouched.
fn namespace_ids(svg: &str, frame: usize) -> String {
    let ids = collect_ids(svg);
    if ids.is_empty() {
        return svg.to_owned();
    }

    let mut out = String::with_capacity(svg.len() + 64);
    let mut rest = svg;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after = &rest[start..];

        if after.starts_with("<!--")
            && let Some(end) = after.find("-->")
        {
            let end = end + "-->".len();
            out.push_str(&after[..end]);
            rest = &after[end..];
            continue;
        }
        if after.starts_with("<![CDATA[")
            && let Some(end) = after.find("]]>")
        {
            let end = end + "]]>".len();
            out.push_str(&after[..end]);
            rest = &after[end..];
            continue;
        }

        let Some(index) = find_tag_end(after) else {
            out.push_str(after);
            rest = "";
            break;
        };
        out.push_str(&rewrite_tag(&after[..index], frame, &ids));
        rest = &after[index..];
    }
    out.push_str(rest);
    out
}

/// Scopes palette CSS variables to one frame.
///
/// Each nested SVG declares `.terminal` palette variables. In a combined
/// document later declarations would otherwise apply to earlier frames. The
/// frame group carries a unique class, so the selector can be narrowed without
/// touching text or literal fills.
fn scope_palette(svg: &str, frame: usize) -> String {
    let Some(start) = svg.find("<style>") else {
        return svg.to_owned();
    };
    let content_start = start + "<style>".len();
    let Some(relative_end) = svg[content_start..].find("</style>") else {
        return svg.to_owned();
    };
    let content_end = content_start + relative_end;
    let content = &svg[content_start..content_end];
    if !content.contains(".terminal") {
        return svg.to_owned();
    }

    let scoped = content.replace(".terminal", &format!(".cast-frame-{frame} .terminal"));
    let mut out = String::with_capacity(svg.len() + 32);
    out.push_str(&svg[..content_start]);
    out.push_str(&scoped);
    out.push_str(&svg[content_end..]);
    out
}

/// Collects all element IDs in the frame.
fn collect_ids(svg: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut rest = svg;
    while let Some(start) = rest.find('<') {
        let after = &rest[start..];
        if (after.starts_with("<!--") || after.starts_with("<![CDATA["))
            && let Some(end) = after.find('>')
        {
            rest = &after[end + 1..];
            continue;
        }
        let Some(index) = find_tag_end(after) else {
            break;
        };
        let tag = &after[..index];
        for &(name_start, name_end, value_start, value_end) in &parse_attributes(tag) {
            if &tag[name_start..name_end] == "id" {
                let id = &tag[value_start..value_end];
                if !id.is_empty() && !ids.iter().any(|known| known == id) {
                    ids.push(id.to_owned());
                }
            }
        }
        rest = &after[index..];
    }
    ids
}

/// Parses attribute name and value ranges from a start tag.
fn parse_attributes(tag: &str) -> Vec<(usize, usize, usize, usize)> {
    let bytes = tag.as_bytes();
    let mut attributes = Vec::new();
    let mut index = 1;
    while index < bytes.len()
        && !bytes[index].is_ascii_whitespace()
        && bytes[index] != b'/'
        && bytes[index] != b'>'
    {
        index += 1;
    }

    while index < bytes.len() {
        while index < bytes.len() && (bytes[index].is_ascii_whitespace() || bytes[index] == b'/') {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] == b'>' {
            break;
        }

        let name_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'/'
            && bytes[index] != b'>'
        {
            index += 1;
        }
        let name_end = index;

        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] != b'=' {
            continue;
        }
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }

        if bytes[index] == b'"' || bytes[index] == b'\'' {
            let quote = bytes[index];
            index += 1;
            let value_start = index;
            while index < bytes.len() && bytes[index] != quote {
                index += 1;
            }
            attributes.push((name_start, name_end, value_start, index));
            if index < bytes.len() {
                index += 1;
            }
        } else {
            let value_start = index;
            while index < bytes.len() && !bytes[index].is_ascii_whitespace() && bytes[index] != b'>'
            {
                index += 1;
            }
            attributes.push((name_start, name_end, value_start, index));
        }
    }
    attributes
}

/// Rewrites IDs and internal references in one start tag.
fn rewrite_tag(tag: &str, frame: usize, ids: &[String]) -> String {
    if !tag.starts_with('<')
        || tag.starts_with("</")
        || tag.starts_with("<!")
        || tag.starts_with("<?")
    {
        return tag.to_owned();
    }

    let attributes = parse_attributes(tag);
    let mut out = String::with_capacity(tag.len() + ids.len() * 8);
    let mut cursor = 0;
    for &(name_start, name_end, value_start, value_end) in &attributes {
        out.push_str(&tag[cursor..value_start]);
        let name = &tag[name_start..name_end];
        let value = &tag[value_start..value_end];

        if name == "id" {
            let _ = write!(out, "f{frame}-{value}");
        } else if (name == "href" || name == "xlink:href") && value.starts_with('#') {
            let _ = write!(out, "#f{frame}-{}", &value[1..]);
        } else {
            let mut rewritten = value.to_owned();
            for id in ids {
                rewritten =
                    rewritten.replace(&format!("url(#{id})"), &format!("url(#f{frame}-{id})"));
            }
            out.push_str(&rewritten);
        }
        cursor = value_end;
    }
    out.push_str(&tag[cursor..]);
    out
}

/// Returns a fingerprint of the rendered screen contents.
///
/// The fingerprint covers the text and all cell attributes, including
/// foreground, background and reverse video, so frames that only change
/// styling or highlighting are not treated as duplicates.
pub fn fingerprint(surface: &Surface, foreground: SrgbaTuple, background: SrgbaTuple) -> String {
    let mut fingerprint = format!("{foreground:?}|{background:?}|");
    let (width, _) = surface.dimensions();
    for (row, line) in surface.screen_lines().iter().enumerate() {
        let _ = write!(fingerprint, "\n{row}:");
        for cell in line.visible_cells() {
            let index = cell.cell_index();
            if index < width {
                let _ = write!(fingerprint, "{index}:{}|{:?}|", cell.str(), cell.attrs());
            }
        }
    }
    fingerprint
}

#[cfg(test)]
mod tests;
