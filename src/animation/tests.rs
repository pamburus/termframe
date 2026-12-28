// std imports
use std::{collections::HashMap, io::Cursor, time::Duration};

// third-party imports
use csscolorparser::Color;
use termwiz::{cell::Cell, color::ColorAttribute, surface::Line};

// local imports
use super::*;
use crate::{Convert, cast::parse, testing::*, theme::Theme};

const TEST_BUDGET: Budget = Budget {
    cells: MAX_CAPTURED_CELLS,
    bytes: u64::MAX,
};

/// Returns options that start replaying a recording at `start_at` with the theme's colors.
fn options<'a>(
    theme: &Theme,
    env: &'a HashMap<String, String>,
    fps: f64,
    start_at: f64,
) -> CaptureOptions<'a> {
    CaptureOptions {
        background: theme.bg.convert(),
        foreground: theme.fg.convert(),
        env,
        fps: fps.try_into().unwrap(),
        max_capture_bytes: u64::MAX,
        start_at,
    }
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
fn frame_durations_hold_the_final_frame_for_max_idle() {
    assert_eq!(
        frame_durations(&[4.0], Duration::from_millis(250)),
        vec![0.25]
    );
    assert_eq!(
        frame_durations(&[4.0], Duration::from_millis(2500)),
        vec![2.5]
    );
    assert_eq!(
        frame_durations(&[0.0, 0.5], Duration::from_millis(2500)),
        vec![0.5, 2.5]
    );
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

#[test]
fn capture_samples_screens_on_regular_ticks() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[(0.0, "one\r\n"), (0.2, "two\r\n"), (1.0, "three")]);
    let capture = sample(&mut terminal, &recording, FPS, 0.0, TEST_BUDGET).unwrap();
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
    let capture = sample(&mut terminal, &recording, FPS, 0.0, TEST_BUDGET).unwrap();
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
    let capture = sample(&mut terminal, &recording, FPS, 0.0, TEST_BUDGET).unwrap();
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
    let capture = sample(&mut terminal, &recording, FPS, 0.0, TEST_BUDGET).unwrap();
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
    let capture = sample(&mut terminal, &recording, FPS, 0.025, TEST_BUDGET).unwrap();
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
    let capture = sample(&mut terminal, &recording, 100.0, 0.5, TEST_BUDGET).unwrap();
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
    let capture = sample(&mut terminal, &recording, 100.0, 0.5, TEST_BUDGET).unwrap();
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
    let capture = sample(&mut terminal, &recording, 100.0, 0.5, TEST_BUDGET).unwrap();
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
    let capture = sample(&mut terminal, &recording, FPS, 99.0, TEST_BUDGET).unwrap();
    assert_eq!(capture.frames.len(), 1);
    assert!(capture.chars().contains("ab"));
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
    let capture = sample(&mut terminal, &recording, FPS, 0.0, TEST_BUDGET).unwrap();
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
    let capture = capture(
        &recording(&[(0.0, "A"), (0.2, "\x1b]11;#ff0000\x07"), (0.4, "B")]),
        &CaptureOptions {
            background: theme.bg.convert(),
            foreground: theme.fg.convert(),
            env: &env,
            fps: FPS.try_into().unwrap(),
            max_capture_bytes: u64::MAX,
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

fn capture_times(capture: &Capture) -> Vec<f64> {
    capture.frames.iter().map(|frame| frame.time).collect()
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
    let error = capture(
        &recording,
        &CaptureOptions {
            background: theme.bg.convert(),
            foreground: theme.fg.convert(),
            env: &env,
            fps: FPS.try_into().unwrap(),
            max_capture_bytes: u64::MAX,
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
        let capture = capture(
            &recording(events),
            &CaptureOptions {
                background: theme.bg.convert(),
                foreground: theme.fg.convert(),
                env: &env,
                fps: FPS.try_into().unwrap(),
                max_capture_bytes: u64::MAX,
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
fn frame_durations_hold_the_final_frame_for_max_idle_at_large_timestamps() {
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
fn capture_chars_collects_all_frames() {
    let capture = capture_events(&[(0.0, "one"), (0.5, "two")]);
    let chars = capture.chars();
    assert!(chars.contains("one"));
    assert!(chars.contains("two"));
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
fn replay_draws_later_text_after_an_overwide_character() {
    for (output, expected) in [("界", "界"), ("界A", "A"), ("❤️", "❤️"), ("©️A", "A")]
    {
        let mut terminal = terminal(1, 1);
        let recording = recording(&[(0.0, "X"), (0.1, output)]);
        let capture = sample(&mut terminal, &recording, FPS, 0.0, TEST_BUDGET).unwrap();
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
        capture(&recording, &options(&theme, &HashMap::new(), fps, 0.0)).unwrap()
    };
    let events = [(0.0, "e"), (0.01, "\u{301}"), (0.5, "XYZ")];
    let split = replay(&events[..], 100.0);
    let joined = replay(&events[..], FPS);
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
fn capture_bounds_distinct_frames() {
    let recording = recording(&[(0.0, "A"), (0.5, ""), (1.0, "B"), (1.5, "C")]);
    let mut terminal = Terminal::new(term::Options {
        cols: Some(recording.width),
        rows: Some(recording.height),
        ..Default::default()
    });
    let budget = 2 * usize::from(recording.width) * usize::from(recording.height);
    let Err(error) = sample(
        &mut terminal,
        &recording,
        FPS,
        0.0,
        Budget {
            cells: budget,
            ..TEST_BUDGET
        },
    ) else {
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
    let capture = sample(&mut terminal, &recording, FPS, 0.0499999998, TEST_BUDGET).unwrap();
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
        let capture = sample(&mut terminal, &recording, FPS, start, TEST_BUDGET).unwrap();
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
    let error = capture(&recording, &options(&theme, &env, FPS, 0.0))
        .err()
        .unwrap();
    assert!(error.to_string().contains("must be positive"));
}

#[test]
fn capture_retains_reverse_video_and_owns_the_snapshot() {
    let mut terminal = terminal(20, 5);
    let recording = recording(&[(0.0, "A"), (0.2, "\r\x1b[7mA"), (0.4, "\r\x1b[7mA")]);
    let capture = sample(&mut terminal, &recording, FPS, 0.0, TEST_BUDGET).unwrap();
    assert_eq!(capture_times(&capture), [0.0, 0.2]);

    terminal
        .feed("\r\x1b[0mB".as_bytes(), std::io::sink())
        .unwrap();
    let retained = capture.frames[1].screen();
    assert!(retained.surface.screen_chars_to_string().starts_with('A'));
    assert!(!same_screen(retained.surface, terminal.screen().surface));
}

#[test]
fn playback_caps_idle_and_resolves_the_sampling_overlap() {
    let capture = crate::testing::capture_at_fps(&[(0.0, "a"), (0.25, "b"), (5.0, "c")], 20.0);
    let playback = capture
        .playback(
            1.0.try_into().unwrap(),
            0.5.try_into().unwrap(),
            20.0.try_into().unwrap(),
        )
        .unwrap();
    assert!(std::ptr::eq(playback.frames(), capture.frames.as_slice()));
    let playback = playback.timing();
    assert_eq!(playback.bounds(), [0.25, 1.25, 2.25]);
    let transitions = playback.transitions(std::convert::identity).unwrap();
    assert_eq!(transitions.ends, [0.025, 0.275, 1.275]);
    assert_eq!(transitions.loop_start, 2.225);
}

#[test]
fn playback_reserves_half_a_short_final_hold_for_the_loop() {
    let playback = Playback::new(3, &[0.25, 0.25, 0.125], 1.0).unwrap();
    let transitions = playback.transitions(std::convert::identity).unwrap();
    assert_eq!(transitions.ends, [0.25, 0.5, 0.5625]);
    assert_eq!(transitions.loop_start, 0.5625);
    assert!(
        Playback::new(1, &[1.0], 0.5)
            .unwrap()
            .transitions(std::convert::identity)
            .is_none()
    );
    assert!(
        Playback::new(2, &[1.0, 1.0], 0.0)
            .unwrap()
            .transitions(std::convert::identity)
            .is_none()
    );
}

#[test]
fn playback_rejects_invalid_overlap() {
    for overlap in [-1.0, f64::NAN, f64::INFINITY] {
        assert!(Playback::new(1, &[1.0], overlap).is_err());
    }
}

#[test]
fn playback_rejects_a_hold_lost_in_cumulative_rounding() {
    let error = Playback::new(2, &[1e16, 1.0], 0.0).err().unwrap();
    assert_eq!(
        error.to_string(),
        "frame timing exceeds animation precision"
    );
}

#[test]
fn playback_caps_incoming_transitions_at_the_next_frame() {
    let playback = Playback::new(3, &[0.25, 0.25, 0.25], 1.0).unwrap();
    let transitions = playback.transitions(std::convert::identity).unwrap();
    assert_eq!(transitions.ends[1], playback.bounds()[1]);
}

#[test]
fn playback_preserves_overlap_representable_in_mapped_coordinates() {
    let playback = Playback::new(2, &[1.0, 1.0], 8e-17).unwrap();
    let position = |seconds| seconds / playback.total() * 100.0;
    let transitions = playback.transitions(position).unwrap();
    assert!(transitions.ends[1] > position(playback.bounds()[0]));
}

#[test]
fn capture_counts_erased_columns_toward_the_grid_limit() {
    let recording = Recording {
        width: 4,
        height: 1,
        ..recording(&[(0.0, "\rA\x1b[K"), (1.0, "\rB\x1b[K")])
    };
    // Erasing trailing blanks can shrink the stored rows, but both grids are four cells.
    let budget = Budget {
        cells: 7,
        ..TEST_BUDGET
    };
    let error = sample(&mut terminal(4, 1), &recording, FPS, 0.0, budget)
        .err()
        .unwrap();
    assert!(matches!(error.downcast_ref(), Some(Error::TooManyFrames)));
}

#[test]
fn replay_bounds_growing_cell_text() {
    let env = HashMap::new();
    let mut options = options(&test_theme(), &env, FPS, 0.0);
    let current_attrs = size_of::<([ColorAttribute; 3], usize, Vec<usize>)>();
    let frame = size_of::<Frame>() + current_attrs + size_of::<Line>() + size_of::<Cell>();
    // Seven bytes fit inline. At eight bytes the last frame needs heap storage.
    for (base, spill) in [("a", 0), ("é", 8), ("€", 9)] {
        let recording = Recording {
            width: 1,
            height: 1,
            ..recording(&[
                (0.0, base),
                (1.0, "\u{301}"),
                (2.0, "\u{301}"),
                (3.0, "\u{301}"),
            ])
        };
        let extra = if spill == 0 {
            0
        } else {
            size_of::<(Vec<u8>, usize)>() + spill
        };
        options.max_capture_bytes = (4 * frame + extra) as u64;
        assert_eq!(capture(&recording, &options).unwrap().frames.len(), 4);
        options.max_capture_bytes -= 1;
        let error = capture(&recording, &options).err().unwrap();
        assert!(matches!(error.downcast_ref(), Some(Error::TooManyFrames)));
    }
}

#[test]
fn capture_charges_true_color_beyond_inline_cell_storage() {
    let env = HashMap::new();
    let mut options = options(&test_theme(), &env, FPS, 0.0);
    let block = size_of::<([ColorAttribute; 3], usize, Vec<usize>)>();
    options.max_capture_bytes =
        (size_of::<Frame>() + block + 5 * size_of::<Line>() + 100 * size_of::<Cell>()) as u64;
    let plain = recording(&[(0.0, "a"), (1.0, "\ra")]);
    let single = capture(&plain, &options).unwrap();
    assert_eq!(single.frames.len(), 1);
    assert_eq!(single.frames.capacity(), 1);
    // Allow one true-color block. A wide character needs two, including
    // the blank continuation column that visible_cells skips.
    options.max_capture_bytes += block as u64;
    for color in [38, 48] {
        let colored = recording(&[(0.0, &format!("\x1b[{color};2;1;2;3ma"))]);
        assert!(capture(&colored, &options).is_ok());
        let wide = recording(&[(0.0, &format!("\x1b[{color};2;1;2;3m界"))]);
        let error = capture(&wide, &options).err().unwrap();
        assert!(matches!(error.downcast_ref(), Some(Error::TooManyFrames)));
    }
}

#[test]
fn capture_limits_frame_vector_growth_to_remaining_bytes() {
    let recording = Recording {
        width: 1,
        height: 1,
        ..recording(&[(0.0, "a"), (1.0, "b"), (2.0, "c"), (3.0, "d"), (4.0, "e")])
    };
    let env = HashMap::new();
    let mut options = options(&test_theme(), &env, FPS, 0.0);
    // Five screens leave room for six slots, so doubling from four to eight would overshoot.
    let screen = size_of::<Line>()
        + size_of::<Cell>()
        + size_of::<([ColorAttribute; 3], usize, Vec<usize>)>();
    options.max_capture_bytes = (5 * screen + 6 * size_of::<Frame>()) as u64;
    let result = capture(&recording, &options).unwrap();
    assert_eq!(result.frames.len(), 5);
    assert!(result.frames.capacity() <= 6);
    options.max_capture_bytes = (5 * (screen + size_of::<Frame>()) - 1) as u64;
    let error = capture(&recording, &options).err().unwrap();
    assert!(matches!(error.downcast_ref(), Some(Error::TooManyFrames)));
}

#[test]
fn capture_cannot_spend_reserved_slots_on_later_screens() {
    let recording = recording(&[
        (0.0, "a"),
        (1.0, "b"),
        (2.0, "c"),
        (3.0, "d"),
        (4.0, "e"),
        (5.0, "f"),
    ]);
    let env = HashMap::new();
    let mut options = options(&test_theme(), &env, FPS, 0.0);
    let screen = 5 * size_of::<Line>()
        + 100 * size_of::<Cell>()
        + size_of::<([ColorAttribute; 3], usize, Vec<usize>)>();
    // The fifth frame can grow the vector to eight slots. With only six slots
    // budgeted, the sixth screen can fit only if the vector stayed smaller.
    options.max_capture_bytes = (6 * (screen + size_of::<Frame>())) as u64;
    match capture(&recording, &options) {
        Ok(result) => {
            assert_eq!(result.frames.len(), 6);
            assert!(result.frames.capacity() <= 6);
        }
        Err(error) => assert!(matches!(error.downcast_ref(), Some(Error::TooManyFrames))),
    }
    options.max_capture_bytes = (6 * screen + 8 * size_of::<Frame>()) as u64;
    assert_eq!(capture(&recording, &options).unwrap().frames.len(), 6);
}
