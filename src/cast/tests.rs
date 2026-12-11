use super::*;
use crate::config::DEFAULT_FPS;
use std::{collections::HashMap, io::Cursor, rc::Rc, time::Duration};

use csscolorparser::Color;
use termframe::Convert;

use crate::{
    config::{Settings, mode::Mode, winstyle::WindowStyleConfig},
    render::{FontMetrics, FontOptions, FontWeights},
    theme::{Palette, Theme},
};

/// Assembles the frames, with the placeholder of the name prefix removed, so assertions can use the
/// plain names.
fn assemble(frames: &[render::svg::RenderedSvg], durations: &[f64]) -> Result<String> {
    super::assemble(frames.to_vec(), durations, &[], None, 0.0, None, None)
        .map(|svg| svg.replace(&id(""), ""))
}

/// Returns the rendered SVG with the prefix of its names removed, so assertions can use the plain
/// names.
fn plain_names(svg: &str) -> String {
    let start = svg.find("@keyframes ").expect("keyframes") + "@keyframes ".len();
    let prefix = &svg[start..start + "tf00000000-".len()];
    assert!(prefix.starts_with("tf") && prefix.ends_with('-'), "{svg}");
    svg.replace(prefix, "")
}

fn frame(width: f32, height: f32, body: &str) -> render::svg::RenderedSvg {
    render::svg::RenderedSvg {
        document: svg::Document::new()
            .set("width", width)
            .set("height", height)
            .add(svg::node::Text::new(body)),
        size: (width, height),
    }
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
                data: "hello".to_owned(),
            },
            Event {
                time: 1.0,
                data: "world".to_owned(),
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
fn parse_v3_accumulates_time_across_non_output_events() {
    let cast = concat!(
        "{\"version\":3,\"term\":{\"cols\":20,\"rows\":5}}\n",
        "# a comment\n",
        "[0.1,\"o\",\"A\"]\n",
        "[0.05,\"m\",\"\"]\n",
        "[0.15,\"o\",\"B\"]\n",
    );
    assert_eq!(
        parse(Cursor::new(cast)).unwrap(),
        recording(&[(0.1, "A"), (0.3, "B")])
    );
}

#[test]
fn parse_v3_rejects_missing_or_invalid_terminal_dimensions() {
    for header in [
        "{\"version\":3}",
        "{\"version\":3,\"term\":{\"cols\":0,\"rows\":5}}",
    ] {
        assert!(parse(Cursor::new(header)).is_err());
    }
}

#[test]
fn parse_v3_rejects_elapsed_time_overflow() {
    let input =
        "{\"version\":3,\"term\":{\"cols\":20,\"rows\":5}}\n[1e19,\"m\",\"\"]\n[1e19,\"o\",\"A\"]";
    let error = parse(Cursor::new(input)).unwrap_err();
    assert!(error.to_string().contains("elapsed time on line 3"));
}

#[test]
fn parse_rejects_unsupported_version() {
    let error = parse(Cursor::new("{\"version\":4,\"width\":80,\"height\":24}\n")).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("unsupported asciicast version 4")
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
    assert_eq!(recording.events[0].data, String::new());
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
fn frame_durations_preserve_short_intervals() {
    let durations = frame_durations(&[0.0, 0.01, 0.02], Duration::from_secs(1));
    assert_eq!(durations, vec![0.01, 0.01, 1.0]);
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
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let frames: Vec<_> = doc
        .root_element()
        .children()
        .filter(|node| node.has_tag_name("g"))
        .map(|group| group.first_element_child().unwrap().text().unwrap().trim())
        .collect();
    assert_eq!(frames, ["a", "b", "c"]);
}

#[test]
fn assemble_rejects_empty_input() {
    let error = assemble(&[], &[]).unwrap_err();
    assert!(error.to_string().contains("no frames"));
}

#[test]
fn assemble_rejects_invalid_durations() {
    for duration in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let error = assemble(&[frame(1.0, 1.0, "")], &[duration]).unwrap_err();
        assert!(error.to_string().contains("durations must be finite"));
    }
}

#[test]
fn assemble_declares_reduced_motion_fallback() {
    let svg = assemble(&[frame(10.0, 5.0, ""), frame(10.0, 5.0, "")], &[1.0, 1.0]).unwrap();
    assert!(
        svg.contains("@media (prefers-reduced-motion: reduce){.frame{animation:none !important;")
    );
    assert!(svg.contains(".frame:last-of-type{opacity:1;visibility:visible;pointer-events:auto}"));
}

#[test]
fn assemble_handles_large_durations() {
    let svg = assemble(&[frame(10.0, 5.0, "")], &[3600.0]).unwrap();
    assert!(svg.contains("animation:f0 3600s"));
}

#[test]
fn screen_changes_with_foreground() {
    use termwiz::{cell::AttributeChange, color::ColorAttribute, surface::Change};

    let mut plain = Surface::new(2, 1);
    plain.add_change("ab");
    let mut colored = Surface::new(2, 1);
    colored.add_change(Change::Attribute(AttributeChange::Foreground(
        ColorAttribute::PaletteIndex(1),
    )));
    colored.add_change("ab");
    assert!(same_screen(&plain, &plain.clone()));
    assert!(!same_screen(&plain, &colored));
}

#[test]
fn screen_changes_with_background() {
    use termwiz::{cell::AttributeChange, color::ColorAttribute, surface::Change};

    let mut plain = Surface::new(2, 1);
    plain.add_change("ab");
    let mut colored = Surface::new(2, 1);
    colored.add_change(Change::Attribute(AttributeChange::Background(
        ColorAttribute::PaletteIndex(4),
    )));
    colored.add_change("ab");
    assert!(!same_screen(&plain, &colored));
}

#[test]
fn screen_changes_with_reverse_video() {
    use termwiz::{cell::AttributeChange, surface::Change};

    let mut plain = Surface::new(2, 1);
    plain.add_change("ab");
    let mut reversed = Surface::new(2, 1);
    reversed.add_change(Change::Attribute(AttributeChange::Reverse(true)));
    reversed.add_change("ab");
    assert!(!same_screen(&plain, &reversed));
}

#[test]
fn screen_changes_with_text() {
    let mut left = Surface::new(4, 1);
    left.add_change("ab");
    let mut right = Surface::new(4, 1);
    right.add_change("cd");
    assert!(!same_screen(&left, &right));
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
                data: data.to_string(),
            })
            .collect(),
    }
}

#[test]
fn capture_samples_screens_on_regular_ticks() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[(0.0, "one\r\n"), (0.2, "two\r\n"), (1.0, "three")]);
    let capture = capture(
        &mut terminal,
        &recording,
        DEFAULT_FPS,
        0.0,
        MAX_CAPTURED_CELLS,
    )
    .unwrap();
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
    let capture = capture(
        &mut terminal,
        &recording,
        DEFAULT_FPS,
        0.0,
        MAX_CAPTURED_CELLS,
    )
    .unwrap();
    assert_eq!(
        capture
            .frames
            .iter()
            .map(|frame| frame.time)
            .collect::<Vec<_>>(),
        vec![0.0, 0.05]
    );
    assert_eq!(capture.frames.len(), 2);
    assert!(
        capture.frames[1]
            .screen
            .screen_chars_to_string()
            .contains("abc")
    );
}

#[test]
fn capture_skips_unchanged_screens() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[(0.0, "same"), (0.2, ""), (0.4, "")]);
    let capture = capture(
        &mut terminal,
        &recording,
        DEFAULT_FPS,
        0.0,
        MAX_CAPTURED_CELLS,
    )
    .unwrap();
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
    let capture = capture(
        &mut terminal,
        &recording,
        DEFAULT_FPS,
        0.0,
        MAX_CAPTURED_CELLS,
    )
    .unwrap();
    assert_eq!(
        capture.frames.len(),
        3,
        "reverse and background changes must be captured"
    );
}

#[test]
fn capture_starts_inside_a_coalesced_burst() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[(0.0, "a"), (0.02, "b"), (0.03, "c"), (0.2, "d")]);
    let capture = capture(
        &mut terminal,
        &recording,
        DEFAULT_FPS,
        0.025,
        MAX_CAPTURED_CELLS,
    )
    .unwrap();
    let times = capture_times(&capture);
    for (time, expected) in times.into_iter().zip([0.025, 0.075, 0.225]) {
        assert!((time - expected).abs() < 1e-12);
    }
    assert_eq!(capture.frames.len(), 3);
    assert!(
        capture.frames[0]
            .screen
            .screen_chars_to_string()
            .contains("ab")
    );
    assert!(
        !capture.frames[0]
            .screen
            .screen_chars_to_string()
            .contains('c')
    );
}

#[test]
fn capture_start_before_first_output_keeps_the_initial_blank_screen() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[(0.8, "A")]);
    let capture = capture(&mut terminal, &recording, 100.0, 0.5, MAX_CAPTURED_CELLS).unwrap();
    assert_eq!(capture_times(&capture), vec![0.5, 0.8]);
    assert!(
        capture.frames[0]
            .screen
            .screen_chars_to_string()
            .trim()
            .is_empty()
    );
}

#[test]
fn capture_start_shows_grapheme_prefix_until_the_mark_arrives() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[(0.0, "e"), (1.0, "\u{301}x")]);
    let capture = capture(&mut terminal, &recording, 100.0, 0.5, MAX_CAPTURED_CELLS).unwrap();
    assert_eq!(capture_times(&capture), vec![0.5, 1.0]);
    assert_eq!(
        capture.frames[0].screen.screen_chars_to_string().trim(),
        "e"
    );
    assert_eq!(
        capture.frames[1].screen.screen_chars_to_string().trim(),
        "e\u{301}x"
    );
}

#[test]
fn capture_start_preserves_partial_escapes_and_alternate_screen() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[
        (0.0, "prompt"),
        (0.1, "\x1b[?1049hAPP"),
        (0.4, "\x1b["),
        (0.6, "2J\x1b[HB"),
        (0.8, "\x1b[?1049l"),
    ]);
    let capture = capture(&mut terminal, &recording, 100.0, 0.5, MAX_CAPTURED_CELLS).unwrap();
    let screens: Vec<_> = capture
        .frames
        .iter()
        .map(|frame| frame.screen.screen_chars_to_string())
        .collect();
    assert_eq!(capture_times(&capture), vec![0.5, 0.6, 0.8]);
    assert_eq!(
        screens
            .iter()
            .map(|screen| screen.trim())
            .collect::<Vec<_>>(),
        ["APP", "B", "prompt"]
    );
}

#[test]
fn capture_keeps_final_screen_when_starting_past_end() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[(0.0, "a"), (0.2, "b")]);
    let capture = capture(
        &mut terminal,
        &recording,
        DEFAULT_FPS,
        99.0,
        MAX_CAPTURED_CELLS,
    )
    .unwrap();
    assert_eq!(capture.frames.len(), 1);
    assert!(capture_chars(&capture).contains("ab"));
    assert_eq!(
        capture
            .frames
            .iter()
            .map(|frame| frame.time)
            .collect::<Vec<_>>(),
        vec![99.0]
    );
}

#[test]
fn capture_empty_recording_keeps_blank_frame() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[]);
    let capture = capture(
        &mut terminal,
        &recording,
        DEFAULT_FPS,
        0.0,
        MAX_CAPTURED_CELLS,
    )
    .unwrap();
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
        crossfade: 0.0,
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
            fps: DEFAULT_FPS,
            start_at: 0.0,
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
fn capture_start_preserves_frame_colors() {
    let theme = test_theme();
    let env = HashMap::new();
    let capture = capture_recording(
        &recording(&[(0.0, "A"), (0.2, "\x1b]11;#ff0000\x07"), (0.4, "B")]),
        &CaptureOptions {
            background: theme.bg.convert(),
            foreground: theme.fg.convert(),
            env: &env,
            fps: DEFAULT_FPS,
            start_at: 0.2,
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
    let svg = plain_names(&render_capture(&capture, &test_render_options(), test_font()).unwrap());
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
    let svg = plain_names(&render_capture(&capture, &options, test_font()).unwrap());

    assert_eq!(frame_parts(&svg).len(), 2);
    assert!(svg.contains("hello"));
    assert!(svg.contains("world"));
    assert!(svg.contains("prefers-reduced-motion"));
    assert!(svg.contains("animation:f0 2s"));
    assert!(svg.contains("font-family=\"monospace\""));
    assert_well_formed(&svg);
    assert_eq!(
        plain_names(&render_capture(&capture, &options, test_font()).unwrap()),
        svg
    );
}

#[test]
fn render_capture_honors_start_time() {
    let theme = test_theme();
    let env = HashMap::new();
    let capture = capture_recording(
        &recording(&[(0.0, "one"), (0.5, "two"), (1.0, "three")]),
        &CaptureOptions {
            background: theme.bg.convert(),
            foreground: theme.fg.convert(),
            env: &env,
            fps: DEFAULT_FPS,
            start_at: 0.5,
        },
    )
    .unwrap();
    let svg = plain_names(&render_capture(&capture, &test_render_options(), test_font()).unwrap());

    assert_eq!(frame_parts(&svg).len(), 2);
    assert!(svg.contains("two"));
    assert!(svg.contains("three"));
}

#[test]
fn render_capture_handles_empty_recording() {
    let capture = capture_events(&[]);
    let svg = plain_names(&render_capture(&capture, &test_render_options(), test_font()).unwrap());

    assert_eq!(frame_parts(&svg).len(), 1);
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
    let svg = plain_names(&render_capture(&capture, &test_render_options(), test_font()).unwrap());
    let frames = frame_parts(&svg);

    assert_eq!(frames.len(), 3);
    assert!(frames[0].contains("#e0e0e0"));
    assert!(frames[1].contains("#00ff00"));
    assert!(frames[2].contains("#00ff00"));
}

fn capture_at_fps(events: &[(f64, &str)], fps: f64) -> Capture {
    let theme = test_theme();
    let env = HashMap::new();
    capture_recording(
        &recording(events),
        &CaptureOptions {
            background: theme.bg.convert(),
            foreground: theme.fg.convert(),
            env: &env,
            fps,
            start_at: 0.0,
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
            fps: DEFAULT_FPS,
            start_at: 0.0,
        },
    )
    .err()
    .unwrap();
    assert!(error.to_string().contains("maximum supported"));
}

#[test]
fn capture_samples_continuous_output_without_waiting_for_a_pause() {
    let capture = capture_at_fps(
        &[
            (0.0, "A"),
            (0.03, "B"),
            (0.06, "C"),
            (0.1, "D"),
            (0.101, "E"),
        ],
        10.0,
    );
    assert_eq!(capture_times(&capture), vec![0.0, 0.1, 0.2]);
    let screens: Vec<_> = capture
        .frames
        .iter()
        .map(|frame| frame.screen.screen_chars_to_string().trim().to_owned())
        .collect();
    assert_eq!(screens, ["A", "ABCD", "ABCDE"]);
}

#[test]
fn capture_keeps_output_on_a_boundary_apart_from_output_just_after_it() {
    let screens = |events: &[(f64, &str)], start_at: f64| {
        let theme = test_theme();
        let env = HashMap::new();
        let capture = capture_recording(
            &recording(events),
            &CaptureOptions {
                background: theme.bg.convert(),
                foreground: theme.fg.convert(),
                env: &env,
                fps: 20.0,
                start_at,
            },
        )
        .unwrap();
        capture
            .frames
            .iter()
            .map(|frame| frame.screen.screen_chars_to_string().trim().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        screens(&[(0.05, "A"), (0.050_000_000_01, "B")], 0.0),
        ["", "A", "AB"]
    );
    assert_eq!(screens(&[(0.05, "A"), (0.1, "B")], 0.0), ["", "A", "AB"]);
    // Roundoff from a later start must not push boundary output into the next sample.
    assert_eq!(
        screens(&[(10.05, "A"), (10.1, "B"), (10.15, "C")], 10.0),
        ["", "A", "AB", "ABC"]
    );
}

#[test]
fn capture_keeps_replay_order_when_timestamps_go_backward() {
    let capture = capture_at_fps(&[(0.0, "A"), (0.2, "B"), (0.1, "C"), (0.3, "D")], 20.0);
    assert_eq!(capture_times(&capture), [0.0, 0.2, 0.3]);
    assert_eq!(
        capture.frames[1].screen.screen_chars_to_string().trim(),
        "ABC"
    );
    assert_eq!(
        capture.frames[2].screen.screen_chars_to_string().trim(),
        "ABCD"
    );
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
fn render_capture_scopes_var_palette_per_frame() {
    let mut options = test_render_options();
    let mut settings = (*options.settings).clone();
    settings.rendering.svg.var_palette = true;
    options.settings = Rc::new(settings);

    let capture = capture_events(&[(0.0, "A"), (0.2, "\x1b]11;#ff0000\x07"), (0.4, "B")]);
    let svg = plain_names(&render_capture(&capture, &options, test_font()).unwrap());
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
fn screen_distinguishes_wide_cells() {
    let mut wide = Surface::new(4, 1);
    wide.add_change("界");
    let mut narrow = Surface::new(4, 1);
    narrow.add_change("ab");

    assert!(!same_screen(&wide, &narrow));
}

#[test]
fn screen_distinguishes_row_positions() {
    use termwiz::surface::{Change, Position};

    let mut top = Surface::new(4, 2);
    top.add_change("ab");
    let mut bottom = Surface::new(4, 2);
    bottom.add_change(Change::CursorPosition {
        x: Position::Absolute(0),
        y: Position::Absolute(1),
    });
    bottom.add_change("ab");

    assert!(!same_screen(&top, &bottom));
}

#[test]
fn render_recording_runs_the_real_pipeline() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/test/input/cast/basic.cast");
    let settings = Rc::new(Settings::default());
    let options = RenderOptions {
        settings,
        theme: Rc::new(test_theme()),
        window: WindowStyleConfig::default().window,
        mode: Mode::Dark,
        title: Some("path title".to_owned()),
        max_idle: Duration::from_millis(1000),
        crossfade: 0.0,
    };
    let recording = parse_file(&path).unwrap();
    let svg = render_recording(&recording, &options, DEFAULT_FPS, 0.0, |capture| {
        assert!(capture.frames.len() >= 2);
        Ok(test_font())
    })
    .unwrap();

    assert!(svg.contains("hello"));
    assert!(svg.contains("world"));
    assert!(svg.contains("path title"));
    assert_well_formed(&svg);
}

#[test]
fn capture_chars_collects_all_frames() {
    let capture = capture_events(&[(0.0, "one"), (0.5, "two")]);
    let chars = capture_chars(&capture);
    assert!(chars.contains("one"));
    assert!(chars.contains("two"));
}

#[test]
fn parse_rejects_missing_event_type() {
    let input = "{\"version\":2,\"width\":4,\"height\":1}\n[0]\n";
    assert!(
        parse(Cursor::new(input))
            .unwrap_err()
            .to_string()
            .contains("line 2")
    );
}

#[test]
fn parse_file_reports_the_bad_recording_path() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let error = parse_file(&path).unwrap_err();
    assert!(error.to_string().contains("Cargo.toml"));
    assert!(format!("{error:#}").contains("invalid cast header"));
}

#[test]
fn render_cast_applies_frame_selection_and_idle_limit() {
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("selection.svg");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/test/input/cast/basic.cast");
    let mut options = test_render_options();
    options.max_idle = Duration::from_millis(250);
    Rc::make_mut(&mut options.settings).font.family =
        crate::config::FontFamilyOption::Multiple(vec!["monospace".to_owned()]);
    let recording = parse_file(&path).unwrap();
    crate::App { font_http: None }
        .render_cast(&recording, &options, DEFAULT_FPS, 0.5, Some(&output))
        .unwrap();
    let svg = plain_names(&std::fs::read_to_string(&output).unwrap());
    assert_well_formed(&svg);
    assert!(svg.contains("animation:f0 0.25s"));
    assert!(svg.contains("world"));
    assert!(!svg.contains("@keyframes f1"));
}

#[test]
fn assemble_rejects_indistinguishable_frame_boundaries() {
    let frames = [frame(10.0, 5.0, "A"), frame(10.0, 5.0, "B")];
    assert!(assemble(&frames, &[1e16, 0.05]).is_err());
}

#[test]
fn default_title_drops_xml_invalid_characters_in_the_svg() {
    let options = RenderOptions {
        settings: Rc::new(Settings::default()),
        theme: Rc::new(test_theme()),
        window: WindowStyleConfig::default().window,
        mode: Mode::Dark,
        title: default_title(Path::new("界\u{1}é\u{ffff}.cast")),
        max_idle: Duration::from_millis(1000),
        crossfade: 0.0,
    };
    let svg = render_capture(&capture_events(&[(0.0, "x")]), &options, test_font()).unwrap();
    assert!(svg.contains("界é.cast"), "{svg}");
    assert_well_formed(&svg);
}

#[test]
fn capture_ignores_cursor_color_queries() {
    let capture = capture_events(&[(0.0, "A\x1b]12;?\x07B"), (0.2, "\x1b]11;#ff0000\x07C")]);
    assert_eq!(capture.frames.len(), 2);
    assert_ne!(capture.frames[0].background, capture.frames[1].background);
    assert!(
        capture.frames[1]
            .screen
            .screen_chars_to_string()
            .contains("ABC")
    );
}

#[test]
fn render_capture_shares_font_faces_without_rewriting_urls() {
    let capture = capture_events(&[(0.0, "A"), (0.2, "B")]);
    for url in [
        "https://example.org/demo.terminal.woff2",
        "data:font/woff2;base64,QUJD",
    ] {
        let mut font = test_font();
        font.faces.push(render::FontFace {
            family: "monospace".into(),
            weight: render::FontWeight::Normal,
            style: None,
            url: url.into(),
            format: None,
            chars: Rc::new(render::CharSetFn::new(|_| true)),
            metrics_match: true,
        });
        let svg = plain_names(&render_capture(&capture, &test_render_options(), font).unwrap());
        assert_eq!(svg.matches("@font-face").count(), 1);
        assert_eq!(svg.matches(url).count(), 1);
        assert!(svg.find("@font-face").unwrap() < svg.find("<g class=\"frame").unwrap());
        assert_well_formed(&svg);
    }
}

#[test]
fn render_capture_shares_window_artwork_and_unchanged_rows() {
    let capture = capture_events(&[
        (0.0, "unchanged\r\nA"),
        (0.2, "B"),
        (0.4, "\x1b]11;#ff0000\x07C"),
    ]);
    let mut options = test_render_options();
    Rc::make_mut(&mut options.settings).window.enabled = true;
    Rc::make_mut(&mut options.settings).window.shadow = true;
    options.window.shadow.enabled = true;

    let result = render_capture(&capture, &options, test_font()).unwrap();
    let document = roxmltree::Document::parse(&result).unwrap();
    let mut ids = HashSet::new();
    for id in document
        .descendants()
        .filter_map(|node| node.attribute("id"))
    {
        assert!(ids.insert(id), "duplicate ID {id}");
    }
    let definitions = document
        .root_element()
        .children()
        .find(|node| node.has_tag_name("defs"))
        .unwrap();
    let backdrops: Vec<_> = document
        .root_element()
        .children()
        .filter(|node| node.has_tag_name("g"))
        .map(|frame| {
            frame
                .descendants()
                .find(|node| node.has_tag_name("use"))
                .unwrap()
                .attribute("href")
                .unwrap()
        })
        .collect();
    assert_eq!(backdrops.len(), 3);
    assert_eq!(backdrops[0], backdrops[1]);
    assert_ne!(backdrops[0], backdrops[2]);
    let red_backdrop = definitions
        .children()
        .find(|node| node.attribute("id") == backdrops[2].strip_prefix('#'))
        .unwrap();
    assert!(
        red_backdrop
            .descendants()
            .any(|node| { node.has_tag_name("rect") && node.attribute("fill") == Some("#ff0000") })
    );
    let rows: Vec<_> = definitions
        .children()
        .filter(|node| {
            node.descendants()
                .filter(|child| child.is_text())
                .filter_map(|child| child.text())
                .map(str::trim)
                .collect::<String>()
                == "unchanged"
        })
        .collect();
    assert_eq!(rows.len(), 1, "{result}");
    let row_href = format!("#{}", rows[0].attribute("id").unwrap());
    assert_eq!(
        document
            .descendants()
            .filter(|node| node.attribute("href") == Some(&row_href))
            .count(),
        3
    );
    for attribute in ["clip-path", "filter", "href"] {
        for value in document
            .descendants()
            .filter_map(|node| node.attribute(attribute))
        {
            let id = value
                .strip_prefix("url(#")
                .and_then(|value| value.strip_suffix(')'))
                .or_else(|| value.strip_prefix('#'))
                .unwrap();
            assert!(ids.contains(id), "missing referenced ID {id}");
        }
    }
    // One window shadow for each background, however many frames use it.
    assert_eq!(
        document
            .descendants()
            .filter(|node| node.has_tag_name("filter"))
            .filter(|node| node
                .attribute("id")
                .is_some_and(|id| id.ends_with("-shadow")))
            .count(),
        2
    );
    assert!(plain_names(&result).contains(".frame:last-of-type{opacity:1;visibility:visible"));
}

#[test]
fn replay_draws_later_text_after_an_overwide_character() {
    for (output, expected) in [("界", "界"), ("界A", "A"), ("❤️", "❤️"), ("©️A", "A")]
    {
        let mut terminal = terminal(1, 1);
        let recording = recording(&[(0.0, "X"), (0.1, output)]);
        let capture = capture(
            &mut terminal,
            &recording,
            DEFAULT_FPS,
            0.0,
            MAX_CAPTURED_CELLS,
        )
        .unwrap();
        assert_eq!(
            capture
                .frames
                .last()
                .unwrap()
                .screen
                .screen_chars_to_string()
                .trim(),
            expected
        );
    }
}

#[test]
fn replay_keeps_current_rendition_on_alternate_screen_entry() {
    let capture = capture_events(&[
        (0.0, "\x1b[31mA"),
        (0.2, "\x1b[?1049hB"),
        (0.4, "\x1b[32mC"),
        (0.6, "\x1b[?1049lD"),
    ]);
    let foreground = |frame: &Frame, col| {
        frame.screen.screen_lines()[0]
            .get_cell(col)
            .unwrap()
            .attrs()
            .foreground()
    };
    assert_eq!(
        foreground(&capture.frames[1], 1),
        foreground(&capture.frames[0], 0)
    );
    assert_ne!(
        foreground(&capture.frames[2], 2),
        foreground(&capture.frames[0], 0)
    );
    assert_eq!(
        foreground(&capture.frames[3], 1),
        foreground(&capture.frames[0], 0)
    );
}

#[test]
fn capture_clear_and_home_replaces_previous_text() {
    let capture = capture_events(&[(0.0, "ABCDEF"), (0.5, "\x1b[2J\x1b[Hxy")]);
    let screen = &capture.frames.last().unwrap().screen;
    assert_eq!(screen.screen_chars_to_string().trim(), "xy");
}

#[test]
fn capture_preserves_combining_marks_at_different_sampling_rates() {
    let replay = |events, fps| {
        let mut recording = recording(events);
        recording.width = 4;
        recording.height = 3;
        let theme = test_theme();
        capture_recording(
            &recording,
            &CaptureOptions::new(&theme, &HashMap::new(), fps, 0.0),
        )
        .unwrap()
    };
    let events = [(0.0, "e"), (0.01, "\u{301}"), (0.5, "XYZ")];
    let split = replay(&events[..], 100.0);
    let joined = replay(&events[..], DEFAULT_FPS);
    let screen = |capture: &Capture| {
        capture
            .frames
            .last()
            .unwrap()
            .screen
            .screen_chars_to_string()
    };
    assert!(split.frames.len() > 1);
    assert_eq!(screen(&split), screen(&joined));
    assert_eq!(screen(&split).trim(), "e\u{301}XYZ");
}

#[test]
fn capture_restores_primary_screen_and_cursor_after_alternate_screen() {
    let capture = capture_events(&[
        (0.0, "prompt> "),
        (0.5, "\x1b[?1049l\x1b[?1049hAPP\x1b[?1049h!"),
        (1.0, "\x1b[?1049l\x1b[?1049lrun"),
    ]);
    let screens: Vec<_> = capture
        .frames
        .iter()
        .map(|frame| frame.screen.screen_chars_to_string())
        .collect();
    assert_eq!(
        screens
            .iter()
            .map(|screen| screen.trim())
            .collect::<Vec<_>>(),
        ["prompt>", "!", "prompt> run"]
    );
}

#[test]
fn capture_applies_completed_control_before_the_next_grapheme() {
    let capture = capture_events(&[(0.0, "A"), (0.2, "\x1b[2J"), (0.4, "\u{301}")]);
    assert_eq!(capture_times(&capture), [0.0, 0.2, 0.4]);
    assert!(
        capture.frames[1]
            .screen
            .screen_chars_to_string()
            .trim()
            .is_empty()
    );
}

#[test]
fn crossfade_paints_the_window_divider_above_the_terminal() {
    let capture = capture_events(&[(0.0, "A"), (0.2, "B")]);
    let mut options = test_render_options();
    Rc::make_mut(&mut options.settings).window.enabled = true;
    options.crossfade = 0.1;
    options.window.header.border.as_mut().unwrap().width = 4.0.into();

    let svg = render_capture(&capture, &options, test_font()).unwrap();
    let document = roxmltree::Document::parse(&svg).unwrap();
    let interior = document
        .descendants()
        .find(|node| {
            node.attribute("clip-path")
                .is_some_and(|clip| clip.ends_with("-cast-window-interior)"))
        })
        .unwrap();
    let overlay = interior.next_sibling_element().unwrap();
    assert!(overlay.has_tag_name("use"));
    let overlay_id = overlay
        .attribute("href")
        .unwrap()
        .strip_prefix('#')
        .unwrap();
    let divider = document
        .descendants()
        .find(|node| node.attribute("id") == Some(overlay_id))
        .unwrap()
        .children()
        .find(|node| node.has_tag_name("line"))
        .unwrap();
    assert_eq!(divider.attribute("stroke-width"), Some("4"));
    let background = interior.first_element_child().unwrap();
    assert_eq!(background.attribute("y"), divider.attribute("y1"));
}

#[test]
fn capture_bounds_distinct_frames() {
    let recording = recording(&[(0.0, "A"), (0.5, ""), (1.0, "B"), (1.5, "C")]);
    let mut terminal = Terminal::new(term::Options {
        cols: Some(recording.width),
        rows: Some(recording.height),
        ..Default::default()
    });
    let budget = 2 * usize::from(recording.width) * usize::from(recording.height);
    let Err(error) = capture(&mut terminal, &recording, DEFAULT_FPS, 0.0, budget) else {
        panic!("capture exceeded its two-frame budget");
    };
    assert!(error.to_string().contains("capture memory budget"));
    assert_eq!(terminal.surface().screen_chars_to_string().trim(), "ABC");
}

#[test]
fn v3_subnanosecond_event_precedes_playback_start() {
    let input = concat!(
        "{\"version\":3,\"term\":{\"cols\":20,\"rows\":5}}\n",
        "[0.0499999996,\"o\",\"A\"]",
    );
    let recording = parse(Cursor::new(input)).unwrap();
    let mut terminal = Terminal::new(term::Options {
        cols: Some(recording.width),
        rows: Some(recording.height),
        ..Default::default()
    });
    let capture = capture(
        &mut terminal,
        &recording,
        DEFAULT_FPS,
        0.0499999998,
        MAX_CAPTURED_CELLS,
    )
    .unwrap();
    assert_eq!(capture.frames.len(), 1);
    assert_eq!(
        capture.frames[0].screen.screen_chars_to_string().trim(),
        "A"
    );
}

#[test]
fn alternate_screen_keeps_cursor_and_uses_erase_color() {
    let capture = capture_events(&[(0.0, "\x1b[2;3H\x1b[44m\x1b[?1049hX")]);
    let screen = &capture.frames[0].screen;
    let contents = screen.screen_chars_to_string();
    assert_eq!(contents.lines().nth(1).unwrap().trim_end(), "  X");
    let mut screen = screen.clone();
    let cells = screen.screen_cells();
    let background = cells[1][2].attrs().background();
    assert_ne!(background, termwiz::color::ColorAttribute::Default);
    assert_eq!(cells[0][0].attrs().background(), background);
}

#[test]
fn v3_fractional_intervals_sum_to_playback_start() {
    for (first, second, start) in [
        ("0.0499999996", "0.2820000004", 0.332),
        ("0.2", "0.928", 1.128),
        ("100.001", "0.001", 100.002),
        ("100001e-3", "1E-3", 100.002),
    ] {
        let input = format!(
            "{{\"version\":3,\"term\":{{\"cols\":20,\"rows\":5}}}}\n[{first},\"m\",\"\"]\n[{second},\"o\",\"A\"]"
        );
        let recording = parse(Cursor::new(input)).unwrap();
        assert_eq!(recording.events[0].time, start);
        let mut terminal = Terminal::new(term::Options {
            cols: Some(recording.width),
            rows: Some(recording.height),
            ..Default::default()
        });
        let capture = capture(
            &mut terminal,
            &recording,
            DEFAULT_FPS,
            start,
            MAX_CAPTURED_CELLS,
        )
        .unwrap();
        assert_eq!(capture.frames.len(), 1);
        assert_eq!(
            capture.frames[0].screen.screen_chars_to_string().trim(),
            "A"
        );
    }
}

#[test]
fn v3_rounds_intervals_to_femtoseconds() {
    let input = concat!(
        "{\"version\":3,\"term\":{\"cols\":20,\"rows\":5}}\n",
        "[1e-20,\"o\",\"A\"]\n",
        "[0.0000000000000006,\"o\",\"B\"]\n",
        "[0.0000000000000004,\"o\",\"C\"]\n",
    );
    let recording = parse(Cursor::new(input)).unwrap();
    let times: Vec<_> = recording.events.iter().map(|event| event.time).collect();
    assert_eq!(times, [0.0, 1e-15, 1e-15]);
}

#[test]
fn capture_rejects_an_empty_grid() {
    let theme = test_theme();
    let env = HashMap::new();
    let recording = Recording {
        width: 0,
        height: 5,
        events: Vec::new(),
    };
    let error = capture_recording(
        &recording,
        &CaptureOptions::new(&theme, &env, DEFAULT_FPS, 0.0),
    )
    .err()
    .unwrap();
    assert!(error.to_string().contains("must be positive"));
}
