use super::*;
use std::{collections::HashMap, io::Cursor, rc::Rc, time::Duration};

use csscolorparser::Color;
use termframe::Convert;

use crate::{
    config::{Settings, mode::Mode, winstyle::WindowStyleConfig},
    render::{FontMetrics, FontOptions, FontWeights},
    theme::{Palette, Theme},
};

fn default_color() -> SrgbaTuple {
    SrgbaTuple::default()
}

fn frame(width: f64, height: f64, body: &str) -> String {
    format!(
        "<svg xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{width}\" height=\"{height}\">{body}</svg>"
    )
}

#[test]
fn parse_reads_header_and_output_events() {
    let input = concat!(
        "{\"version\":2,\"width\":80,\"height\":24}\n",
        "[0.5,\"o\",\"hello\"]\n",
        "[0.6,\"i\",\"ignored\"]\n",
        "[0.7,\"m\",\"marker\"]\n",
        "[0.8,\"r\",\"120x40\"]\n",
        "[1.0,\"o\",\"world\"]\n",
    );
    let recording = parse(Cursor::new(input)).unwrap();
    assert_eq!(recording.width, 80);
    assert_eq!(recording.height, 24);
    assert_eq!(
        recording.events,
        vec![
            Event {
                time: 0.5,
                data: b"hello".to_vec(),
            },
            Event {
                time: 1.0,
                data: b"world".to_vec(),
            },
        ]
    );
}

#[test]
fn parse_skips_blank_lines() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n\n[1,\"o\",\"x\"]\n\n";
    let recording = parse(Cursor::new(input)).unwrap();
    assert_eq!(recording.events.len(), 1);
}

#[test]
fn parse_rejects_empty_input() {
    let error = parse(Cursor::new("")).unwrap_err();
    assert!(error.to_string().contains("empty cast file"));
}

#[test]
fn parse_rejects_missing_version() {
    let error = parse(Cursor::new("{\"width\":80,\"height\":24}\n")).unwrap_err();
    assert!(error.to_string().contains("missing version"));
}

#[test]
fn parse_rejects_unsupported_version() {
    let error = parse(Cursor::new("{\"version\":3,\"width\":80,\"height\":24}\n")).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("unsupported asciicast version 3")
    );
}

#[test]
fn parse_rejects_missing_dimensions() {
    let missing_width = parse(Cursor::new("{\"version\":2,\"height\":24}\n")).unwrap_err();
    assert!(missing_width.to_string().contains("missing width"));

    let missing_height = parse(Cursor::new("{\"version\":2,\"width\":80}\n")).unwrap_err();
    assert!(missing_height.to_string().contains("missing height"));
}

#[test]
fn parse_rejects_zero_dimensions() {
    let error = parse(Cursor::new("{\"version\":2,\"width\":0,\"height\":24}\n")).unwrap_err();
    assert!(error.to_string().contains("greater than zero"));
}

#[test]
fn parse_rejects_oversized_dimensions() {
    let error = parse(Cursor::new(
        "{\"version\":2,\"width\":70000,\"height\":24}\n",
    ))
    .unwrap_err();
    assert!(error.to_string().contains("out of range"));
}

#[test]
fn parse_rejects_malformed_event() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\nnot json\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("line 2"));
}

#[test]
fn parse_rejects_event_without_time() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n[\"o\",\"x\"]\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("no time"));
}

#[test]
fn parse_rejects_negative_time() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n[-1,\"o\",\"x\"]\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("invalid time"));
}

#[test]
fn parse_accepts_empty_output_data() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n[1,\"o\",\"\"]\n";
    let recording = parse(Cursor::new(input)).unwrap();
    assert_eq!(recording.events[0].data, Vec::<u8>::new());
}

#[test]
fn parse_rejects_output_event_without_data() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n[1,\"o\"]\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("line 2"));
}

#[test]
fn parse_rejects_non_string_output_data() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n[1,\"o\",123]\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("line 2"));
    assert!(error.to_string().contains("no string data"));
}

#[test]
fn parse_ignores_unknown_event_with_non_string_data() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n[1,\"i\",123]\n";
    let recording = parse(Cursor::new(input)).unwrap();
    assert!(recording.events.is_empty());
}

#[test]
fn default_title_uses_file_name() {
    assert_eq!(
        default_title(Path::new("/tmp/demo.cast")),
        Some("demo.cast".to_owned())
    );
    assert_eq!(default_title(Path::new("/")), None);
}

#[test]
fn frame_durations_follow_recorded_timing() {
    let durations = frame_durations(&[0.0, 0.5, 2.0], Duration::from_millis(1000));
    assert_eq!(durations, vec![0.5, 1.0, 1.0]);
}

#[test]
fn frame_durations_clamp_long_idle_gaps() {
    let durations = frame_durations(&[0.0, 10.0], Duration::from_millis(1000));
    assert_eq!(durations, vec![1.0, 1.0]);
}

#[test]
fn frame_durations_enforce_minimum() {
    let durations = frame_durations(&[0.0, 0.001, 0.002], Duration::from_millis(1000));
    assert_eq!(durations, vec![0.05, 0.05, 1.0]);
}

#[test]
fn frame_durations_do_not_panic_below_minimum_idle() {
    for idle in [1, 10, 49, 50] {
        let durations = frame_durations(&[0.0, 0.01, 0.02], Duration::from_millis(idle));
        assert_eq!(durations.len(), 3);
        assert!(durations.iter().all(|d| *d >= MIN_FRAME_SECS));
    }
}

#[test]
fn frame_durations_single_frame_holds_final_frame_time() {
    assert_eq!(
        frame_durations(&[4.0], Duration::from_millis(250)),
        vec![0.25],
        "the final hold is clamped by --max-idle"
    );
    assert_eq!(
        frame_durations(&[4.0], Duration::from_millis(2500)),
        vec![1.0]
    );
}

#[test]
fn assemble_single_frame_is_static() {
    let svg = assemble(&[frame(20.0, 10.0, "x")], &[1.0]).unwrap();
    assert!(svg.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(svg.contains("viewBox=\"0 0 20 10\""));
    assert!(svg.contains(
        "@keyframes f0 { 0%,100% { opacity: 1; visibility: visible; pointer-events: auto } }"
    ));
    assert!(svg.contains("animation:f0 1s steps(1,end) infinite"));
    assert!(!svg.contains("@keyframes f1"));
}

#[test]
fn assemble_orders_frames_by_share_of_timeline() {
    let frames = vec![
        frame(10.0, 5.0, "a"),
        frame(10.0, 5.0, "b"),
        frame(10.0, 5.0, "c"),
    ];
    let svg = assemble(&frames, &[1.0, 1.0, 2.0]).unwrap();
    assert!(svg.contains("@keyframes f0 { 0%,25% { opacity: 1; visibility: visible; pointer-events: auto } 25%,100% { opacity: 0; visibility: hidden; pointer-events: none } }"));
    assert!(svg.contains(
        "@keyframes f1 { 0%,25% { opacity: 0; visibility: hidden; pointer-events: none } 25%,50% { opacity: 1; visibility: visible; pointer-events: auto } 50%,100% { opacity: 0; visibility: hidden; pointer-events: none } }"
    ));
    assert!(svg.contains("@keyframes f2 { 0%,50% { opacity: 0; visibility: hidden; pointer-events: none } 50%,100% { opacity: 1; visibility: visible; pointer-events: auto } }"));
    assert!(svg.contains("animation:f0 4s"));
    let first = svg.find(">a<").unwrap();
    let second = svg.find(">b<").unwrap();
    let third = svg.find(">c<").unwrap();
    assert!(first < second && second < third);
}

#[test]
fn assemble_rejects_empty_input() {
    let error = assemble(&[], &[]).unwrap_err();
    assert!(error.to_string().contains("no frames"));
}

#[test]
fn assemble_rejects_mismatched_lengths() {
    let error = assemble(&[frame(1.0, 1.0, "")], &[1.0, 2.0]).unwrap_err();
    assert!(error.to_string().contains("does not match"));
}

#[test]
fn assemble_rejects_invalid_durations() {
    for duration in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let error = assemble(&[frame(1.0, 1.0, "")], &[duration]).unwrap_err();
        assert!(error.to_string().contains("durations must be finite"));
    }
}

#[test]
fn assemble_rejects_frame_without_size() {
    let error = assemble(&["<svg></svg>".to_owned()], &[1.0]).unwrap_err();
    assert!(error.to_string().contains("missing width"));
}

#[test]
fn assemble_rejects_frame_with_invalid_size() {
    let error = assemble(
        &["<svg width=\"wide\" height=\"5\"></svg>".to_owned()],
        &[1.0],
    )
    .unwrap_err();
    assert!(error.to_string().contains("missing width"));
}

#[test]
fn assemble_namespaces_ids_per_frame() {
    let content = "<defs><filter id=\"shadow\"></filter><clipPath id=\"header\"></clipPath></defs>\
        <rect filter=\"url(#shadow)\"/><rect clip-path=\"url(#header)\"/>";
    let frames = vec![frame(10.0, 5.0, content), frame(10.0, 5.0, content)];
    let svg = assemble(&frames, &[1.0, 1.0]).unwrap();

    assert!(svg.contains("id=\"f0-shadow\""));
    assert!(svg.contains("id=\"f1-shadow\""));
    assert!(svg.contains("id=\"f0-header\""));
    assert!(svg.contains("id=\"f1-header\""));
    assert!(svg.contains("url(#f0-shadow)"));
    assert!(svg.contains("url(#f1-shadow)"));
    assert!(!svg.contains("id=\"shadow\""));
    assert!(!svg.contains("url(#shadow)"));
}

#[test]
fn assemble_ids_are_unique_across_frames() {
    let content = "<defs><filter id=\"shadow\"></filter></defs><rect filter=\"url(#shadow)\"/>";
    let frames = vec![
        frame(10.0, 5.0, content),
        frame(10.0, 5.0, content),
        frame(10.0, 5.0, content),
    ];
    let svg = assemble(&frames, &[1.0, 1.0, 1.0]).unwrap();

    let mut ids: Vec<&str> = svg
        .match_indices("id=\"")
        .map(|(index, _)| {
            let rest = &svg[index + 4..];
            &rest[..rest.find('"').unwrap()]
        })
        .collect();
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), count, "ids must be unique: {ids:?}");
}

#[test]
fn assemble_declares_reduced_motion_fallback() {
    let svg = assemble(&[frame(10.0, 5.0, ""), frame(10.0, 5.0, "")], &[1.0, 1.0]).unwrap();
    assert!(svg.contains("@media (prefers-reduced-motion: reduce)"));
    assert!(svg.contains(".frame:last-of-type{opacity:1;visibility:visible;pointer-events:auto}"));
}

#[test]
fn assemble_handles_large_durations() {
    let svg = assemble(&[frame(10.0, 5.0, "")], &[3600.0]).unwrap();
    assert!(svg.contains("animation:f0 3600s"));
}

#[test]
fn fingerprint_changes_with_foreground() {
    use termwiz::{cell::AttributeChange, color::ColorAttribute, surface::Change};

    let plain = Surface::new(2, 1);
    let mut colored = Surface::new(2, 1);
    colored.add_change(Change::Attribute(AttributeChange::Foreground(
        ColorAttribute::PaletteIndex(1),
    )));
    colored.add_change("ab");
    assert_eq!(
        fingerprint(&plain, default_color(), default_color()),
        fingerprint(&Surface::new(2, 1), default_color(), default_color())
    );
    assert_ne!(
        fingerprint(&plain, default_color(), default_color()),
        fingerprint(&colored, default_color(), default_color())
    );
}

#[test]
fn fingerprint_changes_with_background() {
    use termwiz::{cell::AttributeChange, color::ColorAttribute, surface::Change};

    let plain = Surface::new(2, 1);
    let mut colored = Surface::new(2, 1);
    colored.add_change(Change::Attribute(AttributeChange::Background(
        ColorAttribute::PaletteIndex(4),
    )));
    colored.add_change("ab");
    assert_ne!(
        fingerprint(&plain, default_color(), default_color()),
        fingerprint(&colored, default_color(), default_color())
    );
}

#[test]
fn fingerprint_changes_with_reverse_video() {
    use termwiz::{cell::AttributeChange, surface::Change};

    let plain = Surface::new(2, 1);
    let mut reversed = Surface::new(2, 1);
    reversed.add_change(Change::Attribute(AttributeChange::Reverse(true)));
    reversed.add_change("ab");
    assert_ne!(
        fingerprint(&plain, default_color(), default_color()),
        fingerprint(&reversed, default_color(), default_color())
    );
}

#[test]
fn fingerprint_changes_with_text() {
    let mut left = Surface::new(4, 1);
    left.add_change("ab");
    let mut right = Surface::new(4, 1);
    right.add_change("cd");
    assert_ne!(
        fingerprint(&left, default_color(), default_color()),
        fingerprint(&right, default_color(), default_color())
    );
}

fn terminal(cols: u16, rows: u16) -> crate::term::Terminal {
    crate::term::Terminal::new(crate::term::Options {
        cols: Some(cols),
        rows: Some(rows),
        background: None,
        foreground: None,
        env: std::collections::HashMap::new(),
    })
}

fn recording(events: &[(f64, &str)]) -> Recording {
    Recording {
        width: 20,
        height: 5,
        events: events
            .iter()
            .map(|(time, data)| Event {
                time: *time,
                data: data.as_bytes().to_vec(),
            })
            .collect(),
    }
}

#[test]
fn capture_keeps_screens_after_stable_pauses() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[(0.0, "one\r\n"), (0.2, "two\r\n"), (1.0, "three")]);
    let capture = capture(&mut terminal, &recording, Duration::from_millis(80), 0).unwrap();
    assert_eq!(
        capture
            .frames
            .iter()
            .map(|frame| frame.time)
            .collect::<Vec<_>>(),
        vec![0.0, 0.2, 1.0]
    );
    assert_eq!(capture.frames.len(), 3);
}

#[test]
fn capture_coalesces_dense_output() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[(0.0, "a"), (0.01, "b"), (0.02, "c")]);
    let capture = capture(&mut terminal, &recording, Duration::from_millis(80), 0).unwrap();
    assert_eq!(
        capture
            .frames
            .iter()
            .map(|frame| frame.time)
            .collect::<Vec<_>>(),
        vec![0.02]
    );
    assert_eq!(capture.frames.len(), 1);
    assert!(
        capture.frames[0]
            .screen
            .screen_chars_to_string()
            .contains("abc")
    );
}

#[test]
fn capture_skips_unchanged_screens() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[(0.0, "same"), (0.2, ""), (0.4, "")]);
    let capture = capture(&mut terminal, &recording, Duration::from_millis(80), 0).unwrap();
    assert_eq!(capture.frames.len(), 1);
    assert_eq!(
        capture
            .frames
            .iter()
            .map(|frame| frame.time)
            .collect::<Vec<_>>(),
        vec![0.0]
    );
}

#[test]
fn capture_keeps_style_only_changes() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[
        (0.0, "hi"),
        (0.2, "\x1b[1;1H\x1b[7mhi"),
        (0.4, "\x1b[1;1H\x1b[44mhi"),
    ]);
    let capture = capture(&mut terminal, &recording, Duration::from_millis(80), 0).unwrap();
    assert_eq!(
        capture.frames.len(),
        3,
        "reverse and background changes must be captured"
    );
}

#[test]
fn capture_skips_leading_frames() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[(0.0, "a"), (0.2, "b"), (0.4, "c")]);
    let capture = capture(&mut terminal, &recording, Duration::from_millis(80), 1).unwrap();
    assert_eq!(
        capture
            .frames
            .iter()
            .map(|frame| frame.time)
            .collect::<Vec<_>>(),
        vec![0.2, 0.4]
    );
}

#[test]
fn capture_keeps_one_frame_when_skipping_all() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[(0.0, "a"), (0.2, "b")]);
    let capture = capture(&mut terminal, &recording, Duration::from_millis(80), 99).unwrap();
    assert_eq!(capture.frames.len(), 1);
    assert_eq!(
        capture
            .frames
            .iter()
            .map(|frame| frame.time)
            .collect::<Vec<_>>(),
        vec![0.2]
    );
}

#[test]
fn capture_empty_recording_keeps_blank_frame() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[]);
    let capture = capture(&mut terminal, &recording, Duration::from_millis(80), 0).unwrap();
    assert_eq!(capture.frames.len(), 1);
    assert_eq!(
        capture
            .frames
            .iter()
            .map(|frame| frame.time)
            .collect::<Vec<_>>(),
        vec![0.0]
    );
}

fn test_theme() -> Theme {
    Theme {
        bg: "#101010".parse().unwrap(),
        fg: "#e0e0e0".parse().unwrap(),
        bright_fg: None,
        palette: Palette::default(),
    }
}

fn test_render_options() -> RenderOptions {
    let mut settings = Settings::default();
    settings.window.enabled = false;
    RenderOptions {
        settings: Rc::new(settings),
        theme: Rc::new(test_theme()),
        window: WindowStyleConfig::default().window,
        mode: Mode::Dark,
        title: Some("test title".to_owned()),
        max_idle: Duration::from_millis(1000),
    }
}

fn test_font() -> FontOptions {
    FontOptions {
        family: vec!["monospace".to_owned()],
        size: 12.0,
        metrics: FontMetrics {
            width: 7.2,
            ascender: 9.6,
            descender: -2.4,
        },
        faces: Vec::new(),
        weights: FontWeights::default(),
    }
}

fn capture_events(events: &[(f64, &str)]) -> Capture {
    let theme = test_theme();
    let env = HashMap::new();
    capture_recording(
        &recording(events),
        &CaptureOptions {
            background: theme.bg.convert(),
            foreground: theme.fg.convert(),
            env: &env,
            interval: Duration::from_millis(80),
            skip: 0,
        },
    )
    .unwrap()
}

fn frame_parts(svg: &str) -> Vec<&str> {
    svg.split("<g class=\"frame ").skip(1).collect::<Vec<_>>()
}

fn assert_well_formed(svg: &str) {
    roxmltree::Document::parse(svg).unwrap_or_else(|error| panic!("invalid SVG: {error}"));
}

#[test]
fn capture_includes_terminal_colors_in_identity() {
    let capture = capture_events(&[(0.0, "A"), (0.2, "\x1b]11;#ff0000\x07"), (0.4, "B")]);
    let theme = test_theme();
    let red: SrgbaTuple = "#ff0000".parse::<Color>().unwrap().convert();

    assert_eq!(capture.frames.len(), 3);
    assert_eq!(capture.frames[0].background, theme.bg.convert());
    assert_eq!(capture.frames[1].background, red);
    assert_eq!(capture.frames[2].background, red);
}

#[test]
fn capture_includes_foreground_changes() {
    let capture = capture_events(&[(0.0, "A"), (0.2, "\x1b]10;#00ff00\x07"), (0.4, "B")]);
    let green: SrgbaTuple = "#00ff00".parse::<Color>().unwrap().convert();

    assert_eq!(capture.frames.len(), 3);
    assert_eq!(capture.frames[0].foreground, test_theme().fg.convert());
    assert_eq!(capture.frames[1].foreground, green);
    assert_eq!(capture.frames[2].foreground, green);
}

#[test]
fn capture_keeps_consecutive_color_changes() {
    let capture = capture_events(&[
        (0.0, "A"),
        (0.2, "\x1b]11;#ff0000\x07"),
        (0.4, "\x1b]11;#0000ff\x07"),
        (0.6, "B"),
    ]);

    assert_eq!(capture.frames.len(), 4);
    assert_eq!(
        capture.frames[1].background,
        "#ff0000".parse::<Color>().unwrap().convert()
    );
    assert_eq!(
        capture.frames[2].background,
        "#0000ff".parse::<Color>().unwrap().convert()
    );
}

#[test]
fn capture_deduplicates_unchanged_colors_and_cells() {
    let capture = capture_events(&[(0.0, "A"), (0.2, ""), (0.4, "")]);
    assert_eq!(capture.frames.len(), 1);
}

#[test]
fn capture_keeps_final_color_only_change() {
    let capture = capture_events(&[(0.0, "A"), (0.2, "\x1b]11;#ff0000\x07")]);
    assert_eq!(capture.frames.len(), 2);
    assert_eq!(
        capture.frames[1].background,
        "#ff0000".parse::<Color>().unwrap().convert()
    );
}

#[test]
fn capture_skip_preserves_frame_colors() {
    let theme = test_theme();
    let env = HashMap::new();
    let capture = capture_recording(
        &recording(&[(0.0, "A"), (0.2, "\x1b]11;#ff0000\x07"), (0.4, "B")]),
        &CaptureOptions {
            background: theme.bg.convert(),
            foreground: theme.fg.convert(),
            env: &env,
            interval: Duration::from_millis(80),
            skip: 1,
        },
    )
    .unwrap();

    assert_eq!(capture.frames.len(), 2);
    assert_eq!(
        capture.frames[0].background,
        "#ff0000".parse::<Color>().unwrap().convert()
    );
}

#[test]
fn render_capture_uses_each_frames_colors() {
    let capture = capture_events(&[(0.0, "A"), (0.2, "\x1b]11;#ff0000\x07"), (0.4, "B")]);
    let svg = render_capture(&capture, &test_render_options(), test_font()).unwrap();
    let frames = frame_parts(&svg);

    assert_eq!(frames.len(), 3);
    assert!(frames[0].contains("fill=\"#101010\""));
    assert!(frames[1].contains("fill=\"#ff0000\""));
    assert!(frames[2].contains("fill=\"#ff0000\""));
}

#[test]
fn render_capture_renders_window_title() {
    let mut options = test_render_options();
    let mut settings = (*options.settings).clone();
    settings.window.enabled = true;
    options.settings = Rc::new(settings);

    let capture = capture_events(&[(0.0, "hello")]);
    let svg = render_capture(&capture, &options, test_font()).unwrap();

    assert!(svg.contains("test title"));
    assert_well_formed(&svg);
}

#[test]
fn render_capture_renders_full_pipeline() {
    let capture = capture_events(&[(0.0, "hello"), (1.0, "world")]);
    let options = test_render_options();
    let svg = render_capture(&capture, &options, test_font()).unwrap();

    assert_eq!(frame_parts(&svg).len(), 2);
    assert!(svg.contains("hello"));
    assert!(svg.contains("world"));
    assert!(svg.contains("prefers-reduced-motion"));
    assert!(svg.contains("animation:f0 2s"));
    assert!(svg.contains("font-family=\"monospace\""));
    assert_well_formed(&svg);
    assert_eq!(
        render_capture(&capture, &options, test_font()).unwrap(),
        svg
    );
}

#[test]
fn render_capture_honors_frame_skip() {
    let theme = test_theme();
    let env = HashMap::new();
    let capture = capture_recording(
        &recording(&[(0.0, "one"), (0.5, "two"), (1.0, "three")]),
        &CaptureOptions {
            background: theme.bg.convert(),
            foreground: theme.fg.convert(),
            env: &env,
            interval: Duration::from_millis(80),
            skip: 1,
        },
    )
    .unwrap();
    let svg = render_capture(&capture, &test_render_options(), test_font()).unwrap();

    assert_eq!(frame_parts(&svg).len(), 2);
    assert!(svg.contains("two"));
    assert!(svg.contains("three"));
}

#[test]
fn render_capture_handles_empty_recording() {
    let capture = capture_events(&[]);
    let svg = render_capture(&capture, &test_render_options(), test_font()).unwrap();

    assert_eq!(frame_parts(&svg).len(), 1);
    assert_well_formed(&svg);
}

#[test]
fn assemble_rewrites_only_attributes() {
    let body = concat!(
        "<title>id=\"demo\" url(#shadow) href=\"#header\"</title>",
        "<defs><filter id=\"shadow\"></filter><clipPath id=\"header\"></clipPath></defs>",
        "<g filter=\"url(#shadow)\" clip-path=\"url(#header)\" xlink:href=\"#header\"/>",
        "<g style=\"filter:url(#shadow);clip-path:url(#header)\"/>",
        "<text>url(#shadow) href=\"#header\" id=\"demo\"</text>",
        "<text>&lt;id=\"demo\"&gt;</text>"
    );
    let svg = assemble(
        &[frame(10.0, 5.0, body), frame(10.0, 5.0, body)],
        &[1.0, 1.0],
    )
    .unwrap();

    assert!(svg.contains("id=\"f0-shadow\""));
    assert!(svg.contains("id=\"f1-shadow\""));
    assert!(svg.contains("filter=\"url(#f0-shadow)\""));
    assert!(svg.contains("clip-path=\"url(#f0-header)\""));
    assert!(svg.contains("xlink:href=\"#f0-header\""));
    assert!(svg.contains("style=\"filter:url(#f0-shadow);clip-path:url(#f0-header)\""));
    assert!(svg.contains("<title>id=\"demo\" url(#shadow) href=\"#header\"</title>"));
    assert!(svg.contains("<text>url(#shadow) href=\"#header\" id=\"demo\"</text>"));
    assert!(svg.contains("<text>&lt;id=\"demo\"&gt;</text>"));
    assert!(!svg.contains("id=\"f0-f0-"));
    assert_well_formed(&svg);
}

#[test]
fn assemble_preserves_comments_cdata_and_single_quotes() {
    let body = concat!(
        "<!-- <g id=\"shadow\"> -->",
        "<![CDATA[url(#shadow) id=\"demo\"]]>",
        "<g id='shadow' filter='url(#shadow)'/>"
    );
    let svg = assemble(&[frame(10.0, 5.0, body)], &[1.0]).unwrap();

    assert!(svg.contains("<!-- <g id=\"shadow\"> -->"));
    assert!(svg.contains("<![CDATA[url(#shadow) id=\"demo\"]]>"));
    assert!(svg.contains("id='f0-shadow'"));
    assert!(svg.contains("filter='url(#f0-shadow)'"));
    assert_well_formed(&svg);
}

#[test]
fn parse_rejects_event_that_is_not_an_array() {
    let input = "{\"version\":2,\"width\":10,\"height\":5}\n{\"time\":1}\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("is not an array"));
}

#[test]
fn assemble_rejects_overflowing_durations() {
    let frames = vec![frame(10.0, 5.0, ""), frame(10.0, 5.0, "")];
    let error = assemble(&frames, &[f64::MAX, f64::MAX]).unwrap_err();
    assert!(error.to_string().contains("no measurable duration"));
}

#[test]
fn render_capture_uses_each_frames_foreground() {
    let capture = capture_events(&[(0.0, "A"), (0.2, "\x1b]10;#00ff00\x07"), (0.4, "B")]);
    let svg = render_capture(&capture, &test_render_options(), test_font()).unwrap();
    let frames = frame_parts(&svg);

    assert_eq!(frames.len(), 3);
    assert!(frames[0].contains("#e0e0e0"));
    assert!(frames[1].contains("#00ff00"));
    assert!(frames[2].contains("#00ff00"));
}

fn capture_with_interval(events: &[(f64, &str)], millis: u64) -> Capture {
    let theme = test_theme();
    let env = HashMap::new();
    capture_recording(
        &recording(events),
        &CaptureOptions {
            background: theme.bg.convert(),
            foreground: theme.fg.convert(),
            env: &env,
            interval: Duration::from_millis(millis),
            skip: 0,
        },
    )
    .unwrap()
}

fn capture_times(capture: &Capture) -> Vec<f64> {
    capture.frames.iter().map(|frame| frame.time).collect()
}

#[test]
fn parse_accepts_boundary_grid() {
    let input = "{\"version\":2,\"width\":2000,\"height\":1000}\n";
    let recording = parse(Cursor::new(input)).unwrap();
    assert_eq!((recording.width, recording.height), (2000, 1000));
}

#[test]
fn parse_rejects_grid_above_budget() {
    let input = "{\"version\":2,\"width\":2000,\"height\":1001}\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("maximum supported"));
}

#[test]
fn parse_rejects_oversized_empty_recording() {
    let input = "{\"version\":2,\"width\":65535,\"height\":65535}\n";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("maximum supported"));
}

#[test]
fn capture_rejects_oversized_recording() {
    let theme = test_theme();
    let env = HashMap::new();
    let recording = Recording {
        width: 65535,
        height: 65535,
        events: Vec::new(),
    };
    let error = capture_recording(
        &recording,
        &CaptureOptions {
            background: theme.bg.convert(),
            foreground: theme.fg.convert(),
            env: &env,
            interval: Duration::from_millis(80),
            skip: 0,
        },
    )
    .err()
    .unwrap();
    assert!(error.to_string().contains("maximum supported"));
}

#[test]
fn capture_includes_exact_interval_boundary() {
    let capture = capture_with_interval(&[(0.1, "A"), (0.18, "B"), (0.5, "C")], 80);
    assert_eq!(capture_times(&capture), vec![0.1, 0.18, 0.5]);
}

#[test]
fn capture_coalesces_slightly_shorter_gap() {
    let capture = capture_with_interval(&[(0.1, "A"), (0.179, "B"), (0.5, "C")], 80);
    assert_eq!(capture_times(&capture), vec![0.179, 0.5]);
}

#[test]
fn capture_includes_slightly_longer_gap() {
    let capture = capture_with_interval(&[(0.1, "A"), (0.181, "B"), (0.5, "C")], 80);
    assert_eq!(capture_times(&capture), vec![0.1, 0.181, 0.5]);
}

#[test]
fn frame_durations_use_final_hold_for_large_timestamps() {
    assert_eq!(
        frame_durations(&[1e16], Duration::from_millis(1000)),
        vec![1.0]
    );
    assert_eq!(
        frame_durations(&[1e16], Duration::from_millis(250)),
        vec![0.25]
    );
}

#[test]
fn assemble_scopes_palette_to_each_frame() {
    let body = concat!(
        "<style>\n.terminal { --bg: #111111; }\n</style>",
        "<text fill=\"#123456\">.terminal</text>"
    );
    let other = concat!(
        "<style>\n.terminal { --bg: #222222; }\n</style>",
        "<text fill=\"#654321\">.terminal</text>"
    );
    let svg = assemble(
        &[frame(10.0, 5.0, body), frame(10.0, 5.0, other)],
        &[1.0, 1.0],
    )
    .unwrap();

    assert!(svg.contains("class=\"frame cast-frame-0\""));
    assert!(svg.contains("class=\"frame cast-frame-1\""));
    assert!(svg.contains(".cast-frame-0 .terminal { --bg: #111111; }"));
    assert!(svg.contains(".cast-frame-1 .terminal { --bg: #222222; }"));
    assert!(!svg.contains("\n.terminal {"));
    assert!(svg.contains("<text fill=\"#123456\">.terminal</text>"));
    assert_well_formed(&svg);
}

#[test]
fn render_capture_scopes_var_palette_per_frame() {
    let mut options = test_render_options();
    let mut settings = (*options.settings).clone();
    settings.rendering.svg.var_palette = true;
    options.settings = Rc::new(settings);

    let capture = capture_events(&[(0.0, "A"), (0.2, "\x1b]11;#ff0000\x07"), (0.4, "B")]);
    let svg = render_capture(&capture, &options, test_font()).unwrap();
    let frames = frame_parts(&svg);

    assert_eq!(frames.len(), 3);
    assert!(svg.contains(".cast-frame-0 .terminal {"));
    assert!(svg.contains(".cast-frame-1 .terminal {"));
    assert!(svg.contains("--bg: #ff0000;"));
    assert!(!svg.contains("\n.terminal {"));
    assert_well_formed(&svg);
}

#[test]
fn assemble_hides_inactive_frames_from_hit_testing() {
    let svg = assemble(&[frame(10.0, 5.0, ""), frame(10.0, 5.0, "")], &[1.0, 1.0]).unwrap();

    assert!(svg.contains(".frame{opacity:0;visibility:hidden;pointer-events:none}"));
    assert!(svg.contains("visibility: visible; pointer-events: auto"));
    assert!(svg.contains("visibility: hidden; pointer-events: none"));
    assert!(svg.contains(".frame:last-of-type{opacity:1;visibility:visible;pointer-events:auto}"));
}

#[test]
fn namespace_ids_handles_truncated_tag() {
    let input = "<svg id=\"demo\" filter=\"url(#demo)\"";
    assert_eq!(namespace_ids(input, 0), input);
}

#[test]
fn fingerprint_distinguishes_wide_cells() {
    let mut wide = Surface::new(4, 1);
    wide.add_change("界");
    let mut narrow = Surface::new(4, 1);
    narrow.add_change("ab");

    assert_ne!(
        fingerprint(&wide, default_color(), default_color()),
        fingerprint(&narrow, default_color(), default_color())
    );
}

#[test]
fn fingerprint_distinguishes_row_positions() {
    use termwiz::surface::{Change, Position};

    let mut top = Surface::new(4, 2);
    top.add_change("ab");
    let mut bottom = Surface::new(4, 2);
    bottom.add_change(Change::CursorPosition {
        x: Position::Absolute(0),
        y: Position::Absolute(1),
    });
    bottom.add_change("ab");

    assert_ne!(
        fingerprint(&top, default_color(), default_color()),
        fingerprint(&bottom, default_color(), default_color())
    );
}

#[test]
fn render_path_runs_the_real_pipeline() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/test/input/cast/basic.cast");
    let settings = Rc::new(Settings::default());
    let svg = render_path(
        &path,
        &settings,
        Rc::new(test_theme()),
        WindowStyleConfig::default().window,
        Mode::Dark,
        Some("path title".to_owned()),
        Duration::from_millis(80),
        Duration::from_millis(1000),
        0,
        |capture| {
            assert!(capture.frames.len() >= 2);
            Ok(test_font())
        },
    )
    .unwrap();

    assert!(svg.contains("hello"));
    assert!(svg.contains("world"));
    assert!(svg.contains("path title"));
    assert_well_formed(&svg);
}

#[test]
fn namespace_ids_rewrites_unquoted_attributes() {
    let out = namespace_ids("<svg id=shadow filter=url(#shadow)>", 0);
    assert!(out.contains("id=f0-shadow"));
    assert!(out.contains("url(#f0-shadow)"));
}

#[test]
fn capture_chars_collects_all_frames() {
    let capture = capture_events(&[(0.0, "one"), (0.5, "two")]);
    let chars = capture_chars(&capture);
    assert!(chars.contains("one"));
    assert!(chars.contains("two"));
}
