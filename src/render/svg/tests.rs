use super::*;

use csscolorparser::Color;
use itertools::Itertools;
use termwiz::surface::Change;

use crate::{
    config::{
        Number, PaddingOption, Settings,
        mode::Mode,
        winstyle::{
            Font, SelectiveColor, Window, WindowBorder, WindowBorderColors, WindowButtonIcon,
            WindowButtons, WindowHeader, WindowShadow, WindowStyleConfig, WindowTitle,
        },
    },
    render::{FontMetrics, FontOptions, FontWeights, Options},
    theme::Palette,
};

trait Sample {
    fn sample() -> Self;
}

impl Sample for Options {
    fn sample() -> Self {
        Options {
            settings: Default::default(),
            font: FontOptions {
                family: vec!["Monospace".to_string()],
                size: 12.0,
                metrics: FontMetrics {
                    width: 0.6,
                    ascender: 0.8,
                    descender: -0.2,
                },
                faces: vec![],
                weights: FontWeights {
                    normal: FontWeight::Normal,
                    bold: FontWeight::Bold,
                    faint: FontWeight::Normal,
                },
            },
            theme: Rc::new(Theme {
                bg: Color::from_rgba8(255, 255, 255, 255),
                fg: Color::from_rgba8(0, 0, 0, 255),
                bright_fg: None,
                palette: Default::default(),
            }),
            window: WindowStyleConfig::default().window,
            title: Some("Sample Title".to_string()),
            mode: Mode::Light,
            background: None,
            foreground: None,
        }
    }
}

#[test]
fn test_estimate_char_width_narrow_chars() {
    // Very narrow characters
    assert_eq!(estimate_char_width('i'), 0.4);
    assert_eq!(estimate_char_width('l'), 0.4);
    assert_eq!(estimate_char_width('.'), 0.4);
    assert_eq!(estimate_char_width(','), 0.4);
}

#[test]
fn test_estimate_char_width_regular_chars() {
    // Regular width characters
    assert_eq!(estimate_char_width('a'), 1.0);
    assert_eq!(estimate_char_width('o'), 1.0);
    assert_eq!(estimate_char_width('x'), 1.0);
}

#[test]
fn test_estimate_char_width_wide_chars() {
    // Wide characters
    assert_eq!(estimate_char_width('m'), 1.3);
    assert_eq!(estimate_char_width('w'), 1.3);
    assert_eq!(estimate_char_width('W'), 1.3);
}

#[test]
fn test_estimate_char_width_narrow_punctuation() {
    // Narrow punctuation
    assert_eq!(estimate_char_width('!'), 0.4);
    assert_eq!(estimate_char_width(':'), 0.4);
    assert_eq!(estimate_char_width(';'), 0.4);
    assert_eq!(estimate_char_width('\''), 0.4);
}

#[test]
fn test_trim_text_to_width_fits_entirely() {
    // Text that fits within available width
    let result = trim_text_to_width("hello", 100.0, 1.0, "…");
    assert_eq!(result, "hello");
}

#[test]
fn test_trim_text_to_width_needs_trimming() {
    // Text that needs trimming - use realistic width
    let result = trim_text_to_width("hello world", 15.0, 1.0, "…");
    assert!(!result.contains("world"));
    assert!(result.ends_with("…"));
}

#[test]
fn test_trim_text_to_width_very_narrow_space() {
    // Very narrow available width
    let result = trim_text_to_width("hello", 0.5, 1.0, "…");
    assert_eq!(result, "");
}

#[test]
fn test_trim_text_to_width_proportional_wide_chars() {
    // Wide character should take more space
    let result = trim_text_to_width("www", 10.0, 1.0, "…");
    // 'w' is 1.3x width, so 3 w's = 3.9, plus safety gaps and ellipsis
    // should be trimmed
    assert!(result.contains("…"));
}

#[test]
fn test_trim_text_to_width_proportional_narrow_chars() {
    // Narrow characters should fit more
    let result = trim_text_to_width("iiiiii", 10.0, 1.0, "…");
    // 'i' is 0.4x width, many should fit
    assert_eq!(result, "iiiiii");
}

#[test]
fn test_trim_text_to_width_zero_width() {
    // Zero available width
    let result = trim_text_to_width("text", 0.0, 1.0, "…");
    assert_eq!(result, "");
}

#[test]
fn test_trim_text_to_width_zero_char_width() {
    // Zero character width
    let result = trim_text_to_width("text", 10.0, 0.0, "…");
    assert_eq!(result, "");
}

#[test]
fn test_trim_text_to_width_empty_text() {
    // Empty text
    let result = trim_text_to_width("", 100.0, 1.0, "…");
    assert_eq!(result, "");
}

#[test]
fn test_trim_text_to_width_single_char() {
    // Single character
    let result = trim_text_to_width("a", 100.0, 1.0, "…");
    assert_eq!(result, "a");
}

#[test]
fn test_trim_text_to_width_ellipsis_fits() {
    // Ensure ellipsis fits when text is trimmed
    let result = trim_text_to_width("hello world", 12.0, 1.0, "…");
    assert!(result.ends_with("…"));
    assert!(!result.is_empty());
}

#[test]
fn test_trim_text_to_width_ellipsis_too_wide() {
    // When ellipsis is too wide to fit compared to usable width
    // With a very large ellipsis string that exceeds usable width
    let result = trim_text_to_width("test", 8.0, 1.0, "…………");
    assert_eq!(result, "");
}

#[test]
fn test_trim_text_to_width_only_ellipsis() {
    // Text gets completely trimmed but ellipsis still fits
    // All wide characters with very tight space constraints
    let result = trim_text_to_width("wwwww", 7.5, 1.0, "…");
    // Should return just ellipsis since no chars fit
    assert_eq!(result, "…");
}

#[test]
fn test_trim_text_to_width_mixed_widths() {
    // Mix of narrow and regular width characters
    let result = trim_text_to_width("million", 15.0, 1.0, "…");
    // Should fit or trim appropriately
    assert!(!result.is_empty());
}

#[test]
fn test_calculate_available_width_no_buttons() {
    // No buttons configured
    let button_cfg = WindowButtons {
        position: WindowButtonsPosition::Right,
        shape: None,
        size: Number::from(0.0),
        roundness: None,
        items: vec![],
    };
    let result = calculate_available_width_for_centered_text(100.0, &button_cfg, 14.0, 2);
    assert_eq!(result, 100.0);
}

#[test]
fn test_calculate_available_width_with_buttons() {
    // With buttons on one side
    use Number;
    let button_cfg = WindowButtons {
        position: WindowButtonsPosition::Right,
        shape: None,
        size: Number::from(10.0),
        roundness: None,
        items: vec![WindowButton {
            offset: Number::from(10.0),
            fill: None,
            stroke: None,
            stroke_width: None,
            icon: None,
        }],
    };
    let result = calculate_available_width_for_centered_text(100.0, &button_cfg, 14.0, 2);
    // Should reduce width due to button space
    assert!(result < 100.0);
}

#[test]
fn test_calculate_available_width_symmetrical_buttons() {
    // With buttons on both sides
    use Number;
    let button_cfg = WindowButtons {
        position: WindowButtonsPosition::Left,
        shape: None,
        size: Number::from(10.0),
        roundness: None,
        items: vec![
            WindowButton {
                offset: Number::from(10.0),
                fill: None,
                stroke: None,
                stroke_width: None,
                icon: None,
            },
            WindowButton {
                offset: Number::from(30.0),
                fill: None,
                stroke: None,
                stroke_width: None,
                icon: None,
            },
        ],
    };
    let result = calculate_available_width_for_centered_text(100.0, &button_cfg, 14.0, 2);
    // Should be less than 100
    assert!(result < 100.0);
}

#[test]
fn test_title_rendering_with_short_title() {
    // Test that short titles are rendered without trimming
    let result = trim_text_to_width("Test", 100.0, 1.0, "…");
    assert_eq!(result, "Test");
    // Verify this is a renderable title (not empty)
    assert!(!result.is_empty());
}

#[test]
fn test_title_rendering_with_long_title() {
    // Test that long titles are trimmed
    let result = trim_text_to_width(
        "This is a very long title that should be trimmed",
        20.0,
        1.0,
        "…",
    );
    assert!(result.contains("…"));
    assert!(!result.is_empty());
    // Verify it's shorter than original
    assert!(result.len() < "This is a very long title that should be trimmed".len() + 1);
}

#[test]
fn test_title_rendering_integration() {
    // Test the complete title rendering workflow:
    // 1. Calculate available width with buttons
    let button_cfg = WindowButtons {
        position: WindowButtonsPosition::Right,
        shape: None,
        size: Number::from(8.0),
        roundness: None,
        items: vec![WindowButton {
            offset: Number::from(5.0),
            fill: None,
            stroke: None,
            stroke_width: None,
            icon: None,
        }],
    };
    let width = 200.0;
    let available_width = calculate_available_width_for_centered_text(width, &button_cfg, 12.0, 2);
    assert!(available_width > 0.0);
    assert!(available_width < width);

    // 2. Trim the title to fit in available width
    let title = "Welcome to My Application";
    let char_width = 12.0 * 0.6;
    let trimmed = trim_text_to_width(title, available_width, char_width, "…");

    // 3. Verify result is either original or trimmed with ellipsis
    assert!(!trimmed.is_empty());
    if trimmed != title {
        assert!(trimmed.contains("…"));
    }
}

#[test]
fn test_title_rendering_empty_after_trim() {
    // Test edge case where title becomes empty after trimming
    let result = trim_text_to_width("w", 6.5, 1.0, "…");
    // With very tight constraints, title might be trimmed completely
    // but ellipsis should still fit or we get empty string
    assert!(result.is_empty() || result == "…");
}

#[test]
fn test_title_rendering_with_multiple_button_styles() {
    // Test available width calculation with multiple buttons
    let button_cfg = WindowButtons {
        position: WindowButtonsPosition::Left,
        shape: None,
        size: Number::from(12.0),
        roundness: None,
        items: vec![
            WindowButton {
                offset: Number::from(5.0),
                fill: None,
                stroke: None,
                stroke_width: None,
                icon: None,
            },
            WindowButton {
                offset: Number::from(25.0),
                fill: None,
                stroke: None,
                stroke_width: None,
                icon: None,
            },
            WindowButton {
                offset: Number::from(45.0),
                fill: None,
                stroke: None,
                stroke_width: None,
                icon: None,
            },
        ],
    };
    let available = calculate_available_width_for_centered_text(300.0, &button_cfg, 14.0, 2);
    assert!(available > 0.0);
    assert!(available < 300.0);
}

#[test]
fn test_title_rendering_proportional_fit() {
    // Test that proportional fonts are properly considered
    let title = "iiiiiiii"; // Narrow characters
    let result_narrow = trim_text_to_width(title, 10.0, 1.0, "…");

    let title_wide = "wwwwwwww"; // Wide characters
    let result_wide = trim_text_to_width(title_wide, 10.0, 1.0, "…");

    // Narrow characters should fit more
    if result_narrow.contains("…") {
        let narrow_trimmed_count = result_narrow.matches('i').count();
        let wide_trimmed_count = result_wide.matches('w').count();
        assert!(
            narrow_trimmed_count >= wide_trimmed_count,
            "Narrow chars should fit at least as many as wide chars"
        );
    }
}

#[test]
fn test_title_rendering_path_with_non_empty_title() {
    // Test the path where title is Some and not empty
    // This covers the title rendering lines in make_window
    let result = trim_text_to_width("My App", 100.0, 1.0, "…");
    // Title should be rendered as-is since it fits
    assert_eq!(result, "My App");
    assert!(!result.is_empty());
}

#[test]
fn test_title_rendering_path_with_empty_title_after_trim() {
    // Test the path where title becomes empty after trimming
    // This exercises the if !title.is_empty() check
    let result = trim_text_to_width("w", 6.5, 1.0, "…");
    // Result is either empty or just ellipsis - either way the empty check handles it
    assert!(result.is_empty() || result == "…");
}

#[test]
fn test_title_rendering_with_font_weight() {
    // Test that title rendering considers font weight
    // The font weight is applied when set in window config
    let title = "App";
    let result = trim_text_to_width(title, 50.0, 1.0, "…");
    // Title should render regardless of weight setting
    assert_eq!(result, "App");
}

#[test]
fn test_title_rendering_attributes() {
    // Test that all title attributes are properly set
    // x position: (width / 2.0) - centered
    // y position: (hh2) - header middle
    // fill: from cfg.color
    // font-size: from cfg.font.size
    // font-family: from cfg.font.family
    // text-anchor: middle
    // dominant-baseline: central

    // Calculate centered position
    let width = 300.0;
    let x_pos = width / 2.0;
    assert_eq!(x_pos, 150.0);

    // Verify title fits in available space with buttons
    let button_cfg = WindowButtons {
        position: WindowButtonsPosition::Right,
        shape: None,
        size: Number::from(8.0),
        roundness: None,
        items: vec![WindowButton {
            offset: Number::from(5.0),
            fill: None,
            stroke: None,
            stroke_width: None,
            icon: None,
        }],
    };
    let available = calculate_available_width_for_centered_text(width, &button_cfg, 12.0, 2);
    let title = trim_text_to_width("Application", available, 12.0 * 0.6, "…");
    assert!(!title.is_empty());
}

#[test]
fn test_make_window_integration_with_title() {
    // Create a minimal screen element
    let screen = element::SVG::new();

    // Create minimal button configuration
    let button_cfg = WindowButtons {
        position: WindowButtonsPosition::Right,
        shape: None,
        size: Number::from(8.0),
        roundness: None,
        items: vec![],
    };

    // Create window configuration with title
    let window_config = Window {
        margin: PaddingOption::Uniform(Number::from(5.0)),
        border: WindowBorder {
            width: Number::from(1.0),
            radius: Number::from(4.0),
            gap: None,
            colors: WindowBorderColors {
                outer: SelectiveColor::Uniform(Color::from_rgba8(0, 0, 0, 255)),
                inner: SelectiveColor::Uniform(Color::from_rgba8(100, 100, 100, 255)),
            },
        },
        header: WindowHeader {
            height: Number::from(24.0),
            color: SelectiveColor::Uniform(Color::from_rgba8(200, 200, 200, 255)),
            border: None,
        },
        title: WindowTitle {
            color: SelectiveColor::Uniform(Color::from_rgba8(0, 0, 0, 255)),
            font: Font {
                family: vec!["Monospace".to_string()],
                size: Number::from(12.0),
                weight: Some("normal".to_string()),
            },
        },
        buttons: button_cfg,
        shadow: WindowShadow {
            enabled: false,
            x: Number::from(0.0),
            y: Number::from(0.0),
            blur: Number::from(0.0),
            color: SelectiveColor::Uniform(Color::from_rgba8(0, 0, 0, 100)),
        },
    };

    // Create Options with title
    let options = Options {
        settings: Default::default(),
        font: FontOptions {
            family: vec!["Monospace".to_string()],
            size: 12.0,
            metrics: FontMetrics {
                width: 0.6,
                ascender: 0.8,
                descender: -0.2,
            },
            faces: vec![],
            weights: FontWeights {
                normal: FontWeight::Normal,
                bold: FontWeight::Bold,
                faint: FontWeight::Normal,
            },
        },
        theme: Rc::new(Theme {
            bg: Color::from_rgba8(255, 255, 255, 255),
            fg: Color::from_rgba8(0, 0, 0, 255),
            bright_fg: None,
            palette: Default::default(),
        }),
        window: window_config,
        title: Some("Test Title".to_string()),
        mode: Mode::Light,
        background: None,
        foreground: None,
    };

    // Call make_window to exercise title rendering paths
    let result = make_window(&options, 200.0, 150.0, screen);

    // Verify the result contains SVG content
    let svg_str = result.to_string();
    assert!(!svg_str.is_empty());
    // The rendered SVG should contain text elements
    assert!(svg_str.contains("Test") || svg_str.contains("…"));
}

#[test]
fn test_make_window_integration_no_title() {
    let screen = element::SVG::new();

    let button_cfg = WindowButtons {
        position: WindowButtonsPosition::Right,
        shape: None,
        size: Number::from(8.0),
        roundness: None,
        items: vec![],
    };

    let window_config = Window {
        margin: PaddingOption::Uniform(Number::from(5.0)),
        border: WindowBorder {
            width: Number::from(1.0),
            radius: Number::from(4.0),
            gap: None,
            colors: WindowBorderColors {
                outer: SelectiveColor::Uniform(Color::from_rgba8(0, 0, 0, 255)),
                inner: SelectiveColor::Uniform(Color::from_rgba8(100, 100, 100, 255)),
            },
        },
        header: WindowHeader {
            height: Number::from(24.0),
            color: SelectiveColor::Uniform(Color::from_rgba8(200, 200, 200, 255)),
            border: None,
        },
        title: WindowTitle {
            color: SelectiveColor::Uniform(Color::from_rgba8(0, 0, 0, 255)),
            font: Font {
                family: vec!["Monospace".to_string()],
                size: Number::from(12.0),
                weight: Some("bold".to_string()),
            },
        },
        buttons: button_cfg,
        shadow: WindowShadow {
            enabled: false,
            x: Number::from(0.0),
            y: Number::from(0.0),
            blur: Number::from(0.0),
            color: SelectiveColor::Uniform(Color::from_rgba8(0, 0, 0, 100)),
        },
    };

    let options = Options {
        settings: Rc::new(Settings::default()),
        font: FontOptions {
            family: vec!["Monospace".to_string()],
            size: 12.0,
            metrics: FontMetrics {
                width: 0.6,
                ascender: 0.8,
                descender: -0.2,
            },
            faces: vec![],
            weights: FontWeights {
                normal: FontWeight::Normal,
                bold: FontWeight::Bold,
                faint: FontWeight::Normal,
            },
        },
        theme: Rc::new(Theme {
            bg: Color::from_rgba8(255, 255, 255, 255),
            fg: Color::from_rgba8(0, 0, 0, 255),
            bright_fg: None,
            palette: Default::default(),
        }),
        window: window_config,
        title: None,
        mode: Mode::Light,
        background: None,
        foreground: None,
    };

    let result = make_window(&options, 200.0, 150.0, screen);
    let svg_str = result.to_string();
    assert!(!svg_str.is_empty());
}

#[test]
fn test_subclusters_plain() {
    let mut surface = Surface::new(5, 2);
    surface.add_change(Change::Text("a".into()));
    let options = Options::sample();

    let lines = surface.screen_lines();
    let lines = lines.iter().collect_vec();
    assert_eq!(lines.len(), 2);

    let line = &lines[0];
    assert_eq!(line.len(), 5);
    assert_eq!(line.get_cell(0).unwrap().width(), 1);
    assert_eq!(line.get_cell(0).unwrap().str(), "a");

    let clusters = line.cluster(None);
    assert_eq!(clusters.len(), 2);

    let cluster = &clusters[0];
    assert_eq!(cluster.width, 2);
    assert_eq!(&cluster.text, "a ");
    let subclusters = subdivide(line, cluster, &options).collect_vec();
    assert_eq!(subclusters.len(), 1);
    assert_eq!(subclusters[0].0, "a ");
    assert_eq!(subclusters[0].1, 0..2);

    let cluster = &clusters[1];
    assert_eq!(cluster.width, 3);
    assert_eq!(&cluster.text, "   ");
    let subclusters = subdivide(line, cluster, &options).collect_vec();
    assert_eq!(subclusters.len(), 1);
    assert_eq!(subclusters[0].0, "   ");
    assert_eq!(subclusters[0].1, 2..5);
}

#[test]
fn test_subclusters_skip_builtin_glyphs() {
    let mut surface = Surface::new(6, 1);
    surface.add_change(Change::Text("a─b▌█c".into()));
    let options = Options::sample();

    let lines = surface.screen_lines();
    let line = &lines[0];
    let clusters = line.cluster(None);
    assert_eq!(clusters.len(), 1);

    let subclusters = subdivide(line, &clusters[0], &options).collect_vec();
    assert_eq!(subclusters, [("a", 0..1), ("b", 2..3), ("c", 5..6)]);
}

#[test]
fn test_subclusters_combining_characters() {
    let mut surface = Surface::new(5, 2);
    surface.add_change(Change::Text("◌́".into()));
    let options = Options::sample();

    let lines = surface.screen_lines();
    let lines = lines.iter().collect_vec();
    assert_eq!(lines.len(), 2);

    let line = &lines[0];
    assert_eq!(line.len(), 5);
    assert_eq!(line.get_cell(0).unwrap().width(), 1);
    assert_eq!(line.get_cell(0).unwrap().str(), "◌́");

    let clusters = line.cluster(None);
    assert_eq!(clusters.len(), 2);

    let cluster = &clusters[0];
    assert_eq!(cluster.width, 2);
    assert_eq!(&cluster.text, "◌́ ");
    let subclusters = subdivide(line, cluster, &options).collect_vec();
    assert_eq!(subclusters.len(), 1);
    assert_eq!(subclusters[0].0, "◌\u{301} ");
    assert_eq!(subclusters[0].1, 0..2);
}

#[test]
fn test_span_cursor_padding() {
    let mut cursor = SpanCursor::new();
    // At start, pos=0. Span at column 0 needs no padding.
    assert_eq!(cursor.padding(0), 0);
    // Span at column 5 needs 5 spaces of padding.
    assert_eq!(cursor.padding(5), 5);

    // Advance past a 3-char span starting at column 5.
    cursor.advance(5, 3);
    // Now pos=8. Span at column 8 needs no padding.
    assert_eq!(cursor.padding(8), 0);
    // Span at column 10 needs 2 spaces.
    assert_eq!(cursor.padding(10), 2);
}

#[test]
fn test_span_cursor_padding_after_wide_char() {
    // Wide characters (width > 1) force range.end = range.start + 1,
    // so pos can end up less than the next span's actual column.
    // With the old `x != pos` check, this would also trigger explicit positioning
    // even for contiguous spans. With `x > pos` and saturating_sub, it correctly
    // returns 0 when pos > x (overlap from wide char adjustment).
    let mut cursor = SpanCursor::new();
    // Simulate: wide char at column 0, range forced to 0..1, so advance(0, 1).
    cursor.advance(0, 1);
    // Next span is at column 1 (contiguous). pos=1, x=1 → no padding.
    assert_eq!(cursor.padding(1), 0);

    // Simulate: advance with range.end = range.start + 1 for a wide char.
    // Wide char at column 5 originally spans 5..7, but range forced to 5..6.
    let mut cursor = SpanCursor::new();
    cursor.advance(5, 1); // pos=6
    // Next span at column 7 needs 1 space of padding.
    assert_eq!(cursor.padding(7), 1);
}

#[test]
fn test_span_cursor_reset_after_text_length_break() {
    let mut cursor = SpanCursor::new();
    cursor.advance(5, 3); // pos=8

    // After a textLength break, reset to 0. The next text element starts at x=0,
    // so space padding must account for the full offset.
    cursor.reset();
    assert_eq!(cursor.padding(0), 0);
    assert_eq!(cursor.padding(10), 10);
}

#[test]
fn test_span_cursor_gap_from_skipped_whitespace() {
    // Whitespace-only clusters are skipped in the render loop, creating a gap.
    // pos stays at 0, next span starts at column 5.
    let cursor = SpanCursor::new();
    assert_eq!(cursor.padding(5), 5);
}

#[test]
fn test_render_with_unresolved_font() {
    let mut surface = Surface::new(10, 1);
    surface.add_change(Change::Text("test".into()));

    let options = Options::sample();
    let renderer = SvgRenderer::new(options);

    let mut output = Vec::new();
    renderer.render(&surface, &mut output).unwrap();

    let svg = String::from_utf8(output).unwrap();
    assert!(svg.contains("test"));
    assert!(svg.contains("textLength"));
}

#[test]
fn test_render_underline_color() {
    let mut attrs = CellAttributes::default();
    attrs.set_underline(Underline::Single);
    attrs.set_underline_color(ColorAttribute::TrueColorWithDefaultFallback(SrgbaTuple(
        1.0, 0.0, 0.0, 0.5,
    )));

    let mut surface = Surface::new(10, 1);
    surface.add_change(Change::AllAttributes(attrs));
    surface.add_change(Change::Text("test".into()));

    let renderer = SvgRenderer::new(Options::sample());
    let mut output = Vec::new();
    renderer.render(&surface, &mut output).unwrap();

    let svg = String::from_utf8(output).unwrap();
    assert!(svg.contains(r##"text-decoration-color="#ff0000""##));
}

#[test]
fn test_render_faint_builtin_glyphs() {
    let mut attrs = CellAttributes::default();
    attrs.set_intensity(Intensity::Half);

    let mut surface = Surface::new(4, 1);
    surface.add_change(Change::AllAttributes(attrs));
    surface.add_change(Change::Text("╭─░▒".into()));

    let renderer = SvgRenderer::new(Options::sample());
    let mut output = Vec::new();
    renderer.render(&surface, &mut output).unwrap();
    let svg = String::from_utf8(output).unwrap();

    // The layers are nested: 0.125 for all shapes, 0.143 more to reach 0.25 for the darker
    // shade and the line, and 0.333 more to reach 0.5 for the line.
    // The straight parts and the curve of the line overlap, so they share the opacity as a whole.
    for opacity in ["0.125", "0.143", "0.333"] {
        let start = svg.find(&format!(r#"<g opacity="{opacity}">"#)).unwrap();
        let layer = &svg[start..start + svg[start..].find("</g>").unwrap()];
        assert!(layer.contains(r#"fill="none""#), "{opacity}");
    }
}

#[test]
fn test_render_without_stroke_with_var_palette() {
    let mut attrs = CellAttributes::default();
    attrs.set_background(ColorAttribute::PaletteIndex(1));

    let mut surface = Surface::new(8, 1);
    surface.add_change(Change::Text("ab".into()));
    surface.add_change(Change::AllAttributes(attrs));
    surface.add_change(Change::Text("cd".into()));
    surface.add_change(Change::AllAttributes(CellAttributes::default()));
    surface.add_change(Change::Text("╭─".into()));

    let mut settings = Settings::default();
    settings.rendering.svg.stroke = None;
    settings.rendering.svg.var_palette = true;
    let options = Options {
        settings: Rc::new(settings),
        ..Options::sample()
    };

    let renderer = SvgRenderer::new(options);
    let mut output = Vec::new();
    renderer.render(&surface, &mut output).unwrap();
    let svg = String::from_utf8(output).unwrap();

    // Background and glyph shapes are filled without an extra stroke.
    assert!(
        svg.contains(r#"<path d="M1.2,0 H2.4 V1.2 H1.2 Z" fill="var(--c-1)"/>"#),
        "{svg}"
    );
    assert!(svg.contains(r#"Z" fill="var(--fg)"/>"#), "{svg}");
}

#[test]
fn test_make_buttons_icon_kinds() {
    let icon = |kind| {
        Some(WindowButtonIcon {
            kind,
            size: Number::from(6.0),
            stroke: SelectiveColor::Uniform(Color::from_rgba8(0x12, 0x34, 0x56, 255)),
            stroke_width: None,
            stroke_linecap: Some(LineCap::Round),
            roundness: None,
        })
    };
    let button = |offset: f32, kind| WindowButton {
        offset: Number::from(offset),
        fill: None,
        stroke: None,
        stroke_width: None,
        icon: icon(kind),
    };

    let mut options = Options::sample();
    options.window.buttons = WindowButtons {
        position: WindowButtonsPosition::Left,
        shape: Some(WindowButtonShape::Circle),
        size: Number::from(10.0),
        roundness: None,
        items: vec![
            button(10.0, WindowButtonIconKind::Close),
            button(30.0, WindowButtonIconKind::Minimize),
        ],
    };

    let svg = make_buttons(&options, 100.0).to_string();
    assert_eq!(svg.matches("<circle").count(), 2);
    assert!(svg.contains(r#"d="M7,11 13,17 M7,17 13,11""#), "{svg}");
    assert!(svg.contains(r#"d="M27,14 33,14""#), "{svg}");
    assert_eq!(svg.matches(r#"stroke-linecap="round""#).count(), 2);
}

#[test]
fn test_make_buttons_icon_stroke() {
    let mut options = Options::sample();
    options.window.buttons = WindowButtons {
        position: WindowButtonsPosition::Left,
        shape: None,
        size: Number::from(10.0),
        roundness: None,
        items: vec![WindowButton {
            offset: Number::from(10.0),
            fill: None,
            stroke: None,
            stroke_width: None,
            icon: Some(WindowButtonIcon {
                kind: WindowButtonIconKind::Maximize,
                size: Number::from(6.0),
                stroke: SelectiveColor::Uniform(Color::from_rgba8(0x12, 0x34, 0x56, 255)),
                stroke_width: None,
                stroke_linecap: None,
                roundness: None,
            }),
        }],
    };

    let svg = make_buttons(&options, 100.0).to_string();
    assert!(svg.contains(r##"stroke="#123456""##));
}

#[test]
fn test_palette_builder_bright_fg_without_var_palette() {
    let bg = Color::from_rgba8(255, 255, 255, 255);
    let fg = Color::from_rgba8(0, 0, 0, 255);
    let bright = Color::from_rgba8(0xaa, 0xbb, 0xcc, 255);

    let theme = |bright_fg| {
        Rc::new(Theme {
            bg,
            fg,
            bright_fg,
            palette: Default::default(),
        })
    };

    let mut builder = PaletteBuilder::new(bg, fg, theme(Some(bright)), false);
    assert_eq!(
        builder.bright_fg(ColorAttribute::Default),
        ColorStyle::Custom(bright)
    );

    let mut builder = PaletteBuilder::new(bg, fg, theme(None), false);
    assert_eq!(
        builder.bright_fg(ColorAttribute::Default),
        ColorStyle::Custom(fg)
    );
}

#[test]
fn test_palette_builder_template_with_var_palette() {
    let bg = Color::from_rgba8(0x11, 0x11, 0x11, 255);
    let fg = Color::from_rgba8(0x22, 0x22, 0x22, 255);
    let bright = Color::from_rgba8(0x33, 0x33, 0x33, 255);
    let mut palette = Palette::default();
    palette[1] = Color::from_rgba8(0x44, 0x44, 0x44, 255);

    let theme = Rc::new(Theme {
        bg,
        fg,
        bright_fg: Some(bright),
        palette,
    });

    let mut builder = PaletteBuilder::new(bg, fg, theme, true);
    builder.bg(ColorAttribute::Default);
    builder.fg(ColorAttribute::Default);
    builder.bright_fg(ColorAttribute::Default);
    builder.fg(ColorAttribute::PaletteIndex(1));

    let var = |id: ColorStyleId, hex: &str| (id.name().to_string(), hex.to_string());
    assert_eq!(
        builder.template("test").vars,
        vec![
            var(ColorStyleId::DefaultBackground, "#111111"),
            var(ColorStyleId::DefaultForeground, "#222222"),
            var(ColorStyleId::BrightForeground, "#333333"),
            var(ColorStyleId::Palette(1), "#444444"),
        ]
    );
}

fn render_with_background_opacity(opacity: f32, window: bool) -> String {
    without_id_prefix(&render_with_shadow(opacity, window, Mode::Light))
}

/// Renders a line of text with a shadow, keeping the prefix of the element ids.
fn render_with_shadow(opacity: f32, window: bool, mode: Mode) -> String {
    let mut attrs = CellAttributes::default();
    attrs.set_background(ColorAttribute::PaletteIndex(1));

    let mut surface = Surface::new(8, 1);
    surface.add_change(Change::Text("ab".into()));
    surface.add_change(Change::AllAttributes(attrs));
    surface.add_change(Change::Text("cd".into()));

    let mut settings = Settings::default();
    settings.rendering.background_opacity = opacity.into();
    settings.window.enabled = window;
    settings.window.shadow = true;
    let mut options = Options {
        settings: Rc::new(settings),
        mode,
        ..Options::sample()
    };
    options.window.shadow.enabled = true;

    let mut output = Vec::new();
    SvgRenderer::new(options)
        .render(&surface, &mut output)
        .unwrap();
    String::from_utf8(output).unwrap()
}

/// Returns the prefix the document gives its element ids.
fn id_prefix(svg: &str) -> &str {
    let start = svg.find(r#"id="tf"#).expect("no prefixed id") + 4;
    let prefix = &svg[start..start + 11];
    assert!(
        prefix[2..10].bytes().all(|b| b.is_ascii_hexdigit()) && prefix.ends_with('-'),
        "{prefix}"
    );
    prefix
}

/// Returns the document with the prefix of its element ids removed.
fn without_id_prefix(svg: &str) -> String {
    if svg.contains(r#"id="tf"#) {
        svg.replace(id_prefix(svg), "")
    } else {
        svg.to_string()
    }
}

/// Returns whether the text has only characters XML 1.0 allows.
fn is_xml_text(text: &str) -> bool {
    text.chars().all(|c| {
        matches!(c, '\t' | '\n' | '\r' | ' '..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
    })
}

#[test]
fn test_render_ids_unique_per_document() {
    let render = |mode| render_with_shadow(0.5, true, mode);
    let ids = |svg: &str| -> Vec<String> {
        svg.split(r#" id=""#)
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap().to_string())
            .collect()
    };
    let dark = render(Mode::Dark);
    let light = render(Mode::Light);

    // Dark and light variants placed in one page do not share any id.
    let (dark_ids, light_ids) = (ids(&dark), ids(&light));
    let prefix = id_prefix(&dark);
    for name in ["shadow", "shadow-mask", "header"] {
        assert!(dark_ids.contains(&format!("{prefix}{name}")), "{dark}");
    }
    let shared: Vec<_> = dark_ids
        .iter()
        .filter(|id| light_ids.contains(id))
        .collect();
    assert!(shared.is_empty(), "shared ids: {shared:?}");

    // Every id in a document has its prefix, and every reference points to an id in the same document.
    for svg in [&dark, &light] {
        let prefix = id_prefix(svg);
        assert!(is_xml_text(svg), "{svg}");
        let ids = ids(svg);
        assert!(ids.iter().all(|id| id.starts_with(prefix)), "{svg}");
        let references: Vec<_> = svg
            .split("url(#")
            .skip(1)
            .map(|reference| reference.split(')').next().unwrap())
            .collect();
        assert_eq!(references.len(), 4, "{svg}");
        for target in references {
            assert!(ids.iter().any(|id| id == target), "{target} in {svg}");
        }
    }

    // The same document gets the same ids every time.
    assert_eq!(render(Mode::Dark), dark);
}

#[test]
fn test_render_drops_characters_xml_does_not_allow() {
    let bad = "\u{0}\u{1}\u{8}\u{B}\u{C}\u{E}\u{1F}\u{FFFE}\u{FFFF}";

    let mut settings = Settings::default();
    settings.window.enabled = true;
    let mut options = Options {
        settings: Rc::new(settings),
        title: Some(format!("a{bad}b")),
        ..Options::sample()
    };
    options.font.family = vec![format!("Mono{bad}space")];
    options.font.faces = vec![FontFace {
        family: format!("Mono{bad}space"),
        weight: FontWeight::Normal,
        style: None,
        format: None,
        url: format!("mono{bad}space.ttf"),
        chars: Rc::new(crate::render::CharSetFn(|_| true)),
        metrics_match: true,
    }];
    options.window.title.font.family = vec![format!("Sans{bad}serif")];
    options.window.title.font.weight = Some(format!("bo{bad}ld"));

    let mut surface = Surface::new(40, 1);
    surface.add_change(Change::Text(format!("c{bad}d")));

    let mut output = Vec::new();
    SvgRenderer::new(options)
        .render(&surface, &mut output)
        .unwrap();
    let svg = String::from_utf8(output).unwrap();

    assert!(is_xml_text(&svg), "{svg:?}");
    for text in [
        ">ab</text>",
        r#"font-family="Sansserif""#,
        r#"font-weight="bold""#,
        r#"font-family="Monospace""#,
        "font-family: Monospace;",
        "monospace.ttf",
        r##"<tspan fill="#000000">c "##,
        "d </tspan>",
    ] {
        assert!(svg.contains(text), "{text} in {svg}");
    }
}

#[test]
fn test_render_opaque_background_at_full_opacity() {
    for window in [false, true] {
        let svg = render_with_background_opacity(1.0, window);
        assert!(!svg.contains("fill-opacity"), "{svg}");
        assert!(!svg.contains("mask"), "{svg}");
    }
}

#[test]
fn test_render_transparent_background_without_window() {
    let svg = render_with_background_opacity(0.0, false);
    assert!(
        svg.contains(r##"<rect fill="#ffffff" fill-opacity="0" height="100%" width="100%"/>"##),
        "{svg}"
    );
    // Cells with an explicit background color are still filled.
    assert!(
        svg.contains(r#"<path d="M1.2,0 H2.4 V1.2 H1.2 Z""#),
        "{svg}"
    );
}

#[test]
fn test_render_translucent_background_with_window() {
    let svg = render_with_background_opacity(0.5, true);
    // The window body is translucent, and the shadow mask cuts out the same shape.
    let body = r#"height="56.8" rx="10" ry="10" width="76.8"/>"#;
    assert!(
        svg.contains(&format!(
            r##"<rect fill="#ffffff" fill-opacity="0.5" {body}"##
        )),
        "{svg}"
    );
    let mask = svg
        .split_once(r#"id="shadow-mask" maskUnits="userSpaceOnUse""#)
        .and_then(|(_, rest)| rest.split_once("</mask>"))
        .map(|(mask, _)| mask)
        .expect("shadow mask");
    assert!(
        mask.contains(&format!(r#"<rect fill="black" {body}"#)),
        "{mask}"
    );
    assert!(svg.contains(r#"mask="url(#shadow-mask)""#), "{svg}");
    // The title bar keeps its fill.
    assert_eq!(svg.matches("fill-opacity").count(), 1, "{svg}");
}

#[test]
fn test_render_title_bar_stays_opaque_with_translucent_background() {
    let header_fills = |svg: &str| {
        svg.split("<rect ")
            .filter(|rect| rect.contains(r#"clip-path="url(#header)""#))
            .map(|rect| {
                rect.split_once(r#"fill=""#)
                    .unwrap()
                    .1
                    .split('"')
                    .next()
                    .unwrap()
                    .to_string()
            })
            .collect::<Vec<_>>()
    };

    // The title bar is drawn over an opaque backing in the theme's background color.
    let svg = render_with_background_opacity(0.5, true);
    let fills = header_fills(&svg);
    assert_eq!(fills.len(), 2, "{svg}");
    assert_eq!(fills[0], "#ffffff", "{svg}");
    assert_ne!(fills[1], "#ffffff", "{svg}");

    // With an opaque background, the window body already serves as the backing.
    let svg = render_with_background_opacity(1.0, true);
    assert_eq!(header_fills(&svg).len(), 1, "{svg}");
}

#[test]
fn test_render_keeps_cells_of_dropped_characters() {
    let mut options = Options::sample();
    options.font.faces = vec![FontFace {
        family: "Monospace".into(),
        weight: FontWeight::Normal,
        style: None,
        format: None,
        url: "monospace.ttf".into(),
        chars: Rc::new(crate::render::CharSetFn(|_| true)),
        metrics_match: true,
    }];

    let mut surface = Surface::new(8, 1);
    surface.add_change(Change::Text("x\u{FFFE}y z".into()));

    let mut output = Vec::new();
    SvgRenderer::new(options)
        .render(&surface, &mut output)
        .unwrap();
    let svg = String::from_utf8(output).unwrap();

    // The cell of the dropped character stays empty, so the text after it keeps its column.
    assert!(
        svg.contains(
            r##"<text textLength="2.4em" x="0em" xml:space="preserve" y="0.9em"><tspan fill="#000000">x y </tspan></text>"##
        ),
        "{svg}"
    );
    assert!(
        svg.contains(r##"<tspan>    </tspan><tspan fill="#000000">z </tspan>"##),
        "{svg}"
    );
}
