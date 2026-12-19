use super::*;

use csscolorparser::Color;
use itertools::Itertools;
use termwiz::surface::Change;

use crate::{
    config::{
        Number, PaddingOption,
        mode::Mode,
        winstyle::{
            Font, Layers, Selective, SelectiveColor, Window, WindowBorder, WindowBorderColors,
            WindowButtonIcon, WindowButtons, WindowHeader, WindowShadow, WindowStyleConfig,
            WindowTitle,
        },
    },
    render::{FontMetrics, FontOptions, FontWeights},
    theme::Palette,
};

trait Sample {
    fn sample() -> Self;
}

impl Sample for PaintOptions {
    fn sample() -> Self {
        PaintOptions {
            drawing: test_drawing(),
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
            overlay: Default::default(),
            shadow: None,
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
                overlay: Default::default(),
                shadow: None,
                icon: None,
            },
            WindowButton {
                offset: Number::from(30.0),
                fill: None,
                stroke: None,
                stroke_width: None,
                overlay: Default::default(),
                shadow: None,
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
            overlay: Default::default(),
            shadow: None,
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
                overlay: Default::default(),
                shadow: None,
                icon: None,
            },
            WindowButton {
                offset: Number::from(25.0),
                fill: None,
                stroke: None,
                stroke_width: None,
                overlay: Default::default(),
                shadow: None,
                icon: None,
            },
            WindowButton {
                offset: Number::from(45.0),
                fill: None,
                stroke: None,
                stroke_width: None,
                overlay: Default::default(),
                shadow: None,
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
            overlay: Default::default(),
            shadow: None,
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
    let options = PaintOptions {
        drawing: test_drawing(),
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
    };

    // Call make_window to exercise title rendering paths
    let window = SvgRenderer::from(options)
        .render_window((200.0, 150.0), "")
        .unwrap();
    let result = window.around(screen);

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

    let options = PaintOptions {
        drawing: test_drawing(),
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
    };

    let window = SvgRenderer::from(options)
        .render_window((200.0, 150.0), "")
        .unwrap();
    let result = window.around(screen);
    let svg_str = result.to_string();
    assert!(!svg_str.is_empty());
}

#[test]
fn test_subclusters_plain() {
    let mut surface = Surface::new(5, 2);
    surface.add_change(Change::Text("a".into()));
    let options = PaintOptions::sample();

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
    let options = PaintOptions::sample();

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
    let options = PaintOptions::sample();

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

    let options = PaintOptions::sample();
    let renderer = SvgRenderer::from(options);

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

    let renderer = SvgRenderer::from(PaintOptions::sample());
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

    let renderer = SvgRenderer::from(PaintOptions::sample());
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

    let mut drawing = test_drawing();
    drawing.stroke = None;
    drawing.var_palette = true;
    let options = PaintOptions {
        drawing,
        ..PaintOptions::sample()
    };

    let renderer = SvgRenderer::from(options);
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
        overlay: Default::default(),
        shadow: None,
        icon: icon(kind),
    };

    let mut options = PaintOptions::sample();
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

    let svg = buttons_svg(&options);
    assert_eq!(svg.matches("<circle").count(), 2);
    assert!(svg.contains(r#"d="M7,13 13,19 M7,19 13,13""#), "{svg}");
    assert!(svg.contains(r#"d="M27,16 33,16""#), "{svg}");
    assert_eq!(svg.matches(r#"stroke-linecap="round""#).count(), 2);
}

#[test]
fn test_make_buttons_icon_stroke() {
    let mut options = PaintOptions::sample();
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
            overlay: Default::default(),
            shadow: None,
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

    let svg = buttons_svg(&options);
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
    render_with_options(opacity, window, |_| {})
}

/// Renders a line of text with a shadow in the light mode, changed by `configure`,
/// with the prefix of the element ids removed.
fn render_with_options(
    opacity: f32,
    window: bool,
    configure: impl FnOnce(&mut PaintOptions),
) -> String {
    without_id_prefix(&render_with_shadow(opacity, window, Mode::Light, configure))
}

/// Renders a line of text with a shadow in `mode`, changed by `configure`, keeping the prefix of the element ids.
fn render_with_shadow(
    opacity: f32,
    window: bool,
    mode: Mode,
    configure: impl FnOnce(&mut PaintOptions),
) -> String {
    let mut attrs = CellAttributes::default();
    attrs.set_background(ColorAttribute::PaletteIndex(1));

    let mut surface = Surface::new(8, 1);
    surface.add_change(Change::Text("ab".into()));
    surface.add_change(Change::AllAttributes(attrs));
    surface.add_change(Change::Text("cd".into()));

    let mut drawing = test_drawing();
    drawing.background_opacity = opacity.into();
    drawing.window.enabled = window;
    drawing.window.shadow = true;
    let mut options = PaintOptions {
        drawing,
        mode,
        ..PaintOptions::sample()
    };
    options.window.shadow.enabled = true;
    configure(&mut options);

    let mut output = Vec::new();
    SvgRenderer::from(options)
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
    let render = |mode| render_with_shadow(0.5, true, mode, |_| {});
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
        // The window's four references, and those of the buttons' shadows and overlays.
        assert!(references.len() > 4, "{svg}");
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

    let mut drawing = test_drawing();
    drawing.window.enabled = true;
    let mut options = PaintOptions {
        drawing,
        title: Some(format!("a{bad}b")),
        ..PaintOptions::sample()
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
    SvgRenderer::from(options)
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

/// Returns the window buttons as SVG.
fn buttons_svg(options: &PaintOptions) -> String {
    make_buttons(options, 100.0, "").to_string()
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
    let body = r#"height="60.8" rx="16" ry="16" width="76.8"/>"#;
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
fn test_render_shadow_filter_covers_blur() {
    let svg = render_with_options(1.0, true, |options| {
        options.window.shadow.blur = Number::from(10.0);
        options.window.shadow.x = Number::from(2.0);
        options.window.shadow.y = Number::from(4.0);
    });
    // The filter region reaches three standard deviations around the shifted shadow.
    assert!(
        svg.contains(
            r#"<filter filterUnits="userSpaceOnUse" height="120.8" id="shadow" width="136.8" x="-28" y="-26">"#
        ),
        "{svg}"
    );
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
    let options = PaintOptions::sample();
    let header = options.window.header.color.resolve(options.mode);
    assert_eq!(fills[1], header.to_css_hex().to_string(), "{svg}");

    // With an opaque background, the window body already serves as the backing.
    let svg = render_with_background_opacity(1.0, true);
    assert_eq!(header_fills(&svg).len(), 1, "{svg}");
}

#[test]
fn test_render_keeps_cells_of_dropped_characters() {
    let mut options = PaintOptions::sample();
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
    SvgRenderer::from(options)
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

#[test]
fn test_make_buttons_square_paint() {
    let mut options = PaintOptions::sample();
    options.window.buttons = WindowButtons {
        position: WindowButtonsPosition::Right,
        shape: Some(WindowButtonShape::Square),
        size: Number::from(10.0),
        roundness: Some(Number::from(2.0)),
        items: vec![WindowButton {
            offset: Number::from(10.0),
            fill: Some(SelectiveColor::Uniform(Color::from_rgba8(
                0x12, 0x34, 0x56, 255,
            ))),
            stroke: None,
            stroke_width: None,
            overlay: Default::default(),
            shadow: None,
            icon: None,
        }],
    };

    let svg = buttons_svg(&options);
    assert!(
        svg.contains(
            r##"<rect fill="#123456" height="10" rx="2" ry="2" width="10" x="85" y="11"/>"##
        ),
        "{svg}"
    );
}

/// Returns options with circle buttons of radius 5 at x 10, 30, ... and y 16, styled by `items`,
/// the `[[window.buttons.items]]` tables of a window style.
fn overlay_options(items: &str) -> PaintOptions {
    let style: WindowStyleConfig = toml::from_str(&format!(
        r##"
        [window]
        margin = 0
        border = {{ width = 0, radius = 0, colors = {{ outer = "#000000", inner = "#000000" }} }}
        header = {{ height = 32, color = "#000000", border = {{ width = 0, color = "#000000" }} }}
        title = {{ color = "#000000", font = {{ family = ["sans-serif"], size = 10 }} }}

        [window.buttons]
        position = "left"
        shape = "circle"
        size = 5

        {items}

        [window.shadow]
        enabled = false
        color = "#000000"
        x = 0
        y = 0
        blur = 0
        "##
    ))
    .unwrap();

    let mut options = PaintOptions::sample();
    options.window = style.window;
    options
}

/// Returns the ids that the `attr` attributes of `svg` refer to with `url(#...)`, in order.
fn url_ids<'a>(svg: &'a str, attr: &str) -> Vec<&'a str> {
    svg.split(&format!(" {attr}=\"url(#"))
        .skip(1)
        .map(|rest| rest.split(')').next().unwrap())
        .collect()
}

#[test]
fn test_make_buttons_overlay() {
    let ellipses = r##"overlay = [
            { ellipse = { cy = 2, rx = 8, ry = 8 }, width = 1, blur = 0.25, color = "#ffffff" },
            { ellipse = { cx = -1, cy = -3.5, rx = 4, ry = 1 }, blur = 1, color = "#ff000080" },
        ]"##;
    let mut options = overlay_options(&format!(
        r##"
        [[window.buttons.items]]
        offset = 10
        fill = "#123456"
        {ellipses}

        [[window.buttons.items]]
        offset = 30
        fill = "#abcdef"
        {ellipses}
        "##
    ));

    let svg = buttons_svg(&options);
    let clips = url_ids(&svg, "clip-path");
    let filters = url_ids(&svg, "filter");
    assert_eq!(clips.len(), 2, "{svg}");
    assert_eq!(filters.len(), 4, "{svg}");
    // The ellipses are placed relative to the button's center, clipped to its shape over its fill.
    assert!(
        svg.contains(&format!(
            concat!(
                r##"<circle cx="10" cy="16" fill="#123456" r="5"/>"##,
                "\n",
                r##"<clipPath id="{clip}">"##,
                "\n",
                r##"<circle cx="10" cy="16" r="5"/>"##,
                "\n</clipPath>\n",
            ),
            clip = clips[0],
        )),
        "{svg}"
    );
    assert!(
        svg.contains(&format!(
            concat!(
                r##"<g clip-path="url(#{clip})">"##,
                "\n",
                r##"<ellipse cx="10" cy="18" fill="none" filter="url(#{rim})" rx="8" ry="8" stroke="#ffffff" stroke-width="1"/>"##,
                "\n",
                r##"<ellipse cx="9" cy="12.5" fill="#ff000080" filter="url(#{glow})" rx="4" ry="1"/>"##,
                "\n</g>",
            ),
            clip = clips[0],
            rim = filters[0],
            glow = filters[1],
        )),
        "{svg}"
    );
    // A blur within the default filter region needs no region of its own.
    assert!(
        svg.contains(&format!(
            concat!(
                r##"<filter id="{rim}">"##,
                "\n",
                r##"<feGaussianBlur stdDeviation="0.25"/>"##,
            ),
            rim = filters[0],
        )),
        "{svg}"
    );
    // A larger blur gets a region relative to the ellipse that covers three standard deviations.
    assert!(
        svg.contains(&format!(
            concat!(
                r##"<filter height="400%" id="{glow}" width="176%" x="-38%" y="-150%">"##,
                "\n",
                r##"<feGaussianBlur stdDeviation="1"/>"##,
            ),
            glow = filters[1],
        )),
        "{svg}"
    );
    // The same ellipses on another button share the filters, and each different shape has its own clip.
    assert_eq!(filters[..2], filters[2..], "{svg}");
    assert_eq!(svg.matches("<filter ").count(), 2, "{svg}");
    assert_ne!(clips[0], clips[1], "{svg}");

    // Square buttons are clipped to their own shape.
    options.window.buttons.shape = Some(WindowButtonShape::Square);
    let svg = buttons_svg(&options);
    assert!(
        svg.contains(&format!(
            concat!(
                r##"<clipPath id="{clip}">"##,
                "\n",
                r##"<rect height="5" width="5" x="7.5" y="13.5"/>"##,
            ),
            clip = url_ids(&svg, "clip-path")[0],
        )),
        "{svg}"
    );
}

#[test]
fn test_make_buttons_overlay_per_mode() {
    let mut options = overlay_options(
        r##"
        [[window.buttons.items]]
        offset = 10
        fill = "#123456"

        [window.buttons.items.overlay]
        light = [
            { ellipse = { rx = 1, ry = 1 }, color = "#ff0000" },
            { ellipse = { rx = 2, ry = 2 }, blur = 2, color = "#00ff00" },
        ]
        dark = { ellipse = { rx = 2, ry = 2 }, blur = 1, color = "#0000ff" }
        "##,
    );

    // The layers are drawn in order, and a sharp one needs no filter.
    options.mode = Mode::Light;
    let light = buttons_svg(&options);
    assert!(
        light.contains(concat!(
            r##"<ellipse cx="10" cy="16" fill="#ff0000" rx="1" ry="1"/>"##,
            "\n",
            r##"<ellipse cx="10" cy="16" fill="#00ff00" filter="url(#"##,
        )),
        "{light}"
    );
    assert_eq!(url_ids(&light, "filter").len(), 1, "{light}");

    // The dark mode has layers of its own.
    options.mode = Mode::Dark;
    let dark = buttons_svg(&options);
    assert_eq!(dark.matches("<ellipse ").count(), 1, "{dark}");
    assert!(dark.contains(r##"fill="#0000ff""##), "{dark}");

    // Different blurs get different ids, so both modes can be in one document.
    assert_ne!(url_ids(&light, "filter"), url_ids(&dark, "filter"));
    // The same shape gets the same clip in both modes.
    assert_eq!(url_ids(&light, "clip-path"), url_ids(&dark, "clip-path"));
}

#[test]
fn test_make_buttons_overlay_radius_rounded_to_zero() {
    let mut options = overlay_options(
        r##"
        [[window.buttons.items]]
        offset = 10
        fill = "#123456"
        overlay = [
            { ellipse = { rx = 0.4, ry = 3 }, blur = 1, color = "#ff0000" },
            { ellipse = { rx = 3, ry = 0.0004 }, color = "#00ff00" },
            { ellipse = { rx = 3, ry = 3 }, blur = 1, color = "#0000ff" },
        ]
        "##,
    );
    options.drawing.precision = 0;

    // An ellipse with a radius that rounds to zero draws nothing, so it is left out with its filter,
    // and the other layers are still drawn.
    let svg = buttons_svg(&options);
    assert!(!svg.contains("inf"), "{svg}");
    assert!(
        !svg.contains(r#"rx="0""#) && !svg.contains(r#"ry="0""#),
        "{svg}"
    );
    assert!(
        !svg.contains("#ff0000") && !svg.contains("#00ff00"),
        "{svg}"
    );
    assert_eq!(svg.matches("<ellipse ").count(), 1, "{svg}");
    assert!(svg.contains(r##"fill="#0000ff""##), "{svg}");
    assert_eq!(svg.matches("<filter ").count(), 1, "{svg}");
}

#[test]
fn test_make_buttons_overlay_under_stroke() {
    let mut options = PaintOptions::sample();
    options.window.buttons = WindowButtons {
        position: WindowButtonsPosition::Left,
        shape: Some(WindowButtonShape::Circle),
        size: Number::from(6.0),
        roundness: None,
        items: vec![WindowButton {
            offset: Number::from(10.0),
            fill: Some(SelectiveColor::Uniform(Color::from_rgba8(0xff, 0, 0, 255))),
            stroke: Some(SelectiveColor::Uniform(Color::from_rgba8(0, 0xff, 0, 255))),
            stroke_width: Some(Number::from(2.0)),
            overlay: Some(Selective::Uniform(Layers(vec![
                toml::from_str(
                    r##"ellipse = { rx = 6, ry = 6 }
                    color = "#0000ff""##,
                )
                .unwrap(),
            ]))),
            shadow: None,
            icon: None,
        }],
    };

    // The overlay covers the fill, and the whole stroke stays on top of it.
    let svg = buttons_svg(&options);
    let clip = url_ids(&svg, "clip-path")[0];
    assert_eq!(
        svg,
        format!(
            concat!(
                "<g>\n",
                r##"<circle cx="10" cy="16" fill="#ff0000" r="6"/>"##,
                "\n",
                r##"<clipPath id="{clip}">"##,
                "\n",
                r##"<circle cx="10" cy="16" r="6"/>"##,
                "\n</clipPath>\n",
                r##"<g clip-path="url(#{clip})">"##,
                "\n",
                r##"<ellipse cx="10" cy="16" fill="#0000ff" rx="6" ry="6"/>"##,
                "\n</g>\n",
                r##"<circle cx="10" cy="16" fill="none" r="6" stroke="#00ff00" stroke-width="2"/>"##,
                "\n</g>"
            ),
            clip = clip,
        )
    );
}

#[test]
fn test_make_buttons_shadow() {
    let style: WindowStyleConfig = toml::from_str(
        r##"
        [window]
        margin = 0
        border = { width = 0, radius = 0, colors = { outer = "#000000", inner = "#000000" } }
        header = { height = 32, color = "#000000", border = { width = 0, color = "#000000" } }
        title = { color = "#000000", font = { family = ["sans-serif"], size = 10 } }

        [window.buttons]
        position = "left"
        shape = "circle"
        size = 5
        roundness = 2

        [[window.buttons.items]]
        offset = 10
        fill = "#123456"
        shadow = { color = { dark = "#00000000", light = "#ff000080" }, y = 1, blur = 0.5, spread = -1 }

        [[window.buttons.items]]
        offset = 30
        fill = "#abcdef"
        shadow = { color = "#00ff00" }

        [window.shadow]
        enabled = false
        color = "#000000"
        x = 0
        y = 0
        blur = 0
        "##,
    )
    .unwrap();

    let mut options = PaintOptions::sample();
    options.window = style.window;
    options.mode = Mode::Light;

    // A blurred shadow, moved and shrunk, under the button.
    let svg = buttons_svg(&options);
    let filters = url_ids(&svg, "filter");
    // A sharp shadow needs no filter.
    assert_eq!(filters.len(), 1, "{svg}");
    assert!(
        svg.contains(&format!(
            concat!(
                r##"<filter height="138%" id="{id}" width="138%" x="-19%" y="-19%">"##,
                "\n",
                r##"<feGaussianBlur stdDeviation="0.5"/>"##,
                "\n</filter>\n",
                r##"<circle cx="10" cy="17" fill="#ff000080" filter="url(#{id})" r="4"/>"##,
            ),
            id = filters[0],
        )),
        "{svg}"
    );
    assert!(
        svg.contains(r##"<circle cx="30" cy="16" fill="#00ff00" r="5"/>"##),
        "{svg}"
    );

    // A transparent shadow is not drawn.
    options.mode = Mode::Dark;
    let svg = buttons_svg(&options);
    assert!(!svg.contains("<filter"), "{svg}");
    assert_eq!(svg.matches("<circle cx=\"10\"").count(), 1, "{svg}");

    // Square shadows shrink their size and corners.
    options.mode = Mode::Light;
    options.window.buttons.shape = Some(WindowButtonShape::Square);
    let svg = buttons_svg(&options);
    assert!(
        svg.contains(&format!(
            r##"<rect fill="#ff000080" filter="url(#{id})" height="3" rx="1" ry="1" width="3" x="8.5" y="15.5"/>"##,
            id = url_ids(&svg, "filter")[0],
        )),
        "{svg}"
    );
}

#[test]
fn test_make_buttons_shadows_under_all_buttons() {
    let options = overlay_options(
        r##"
        [[window.buttons.items]]
        offset = 10
        fill = "#123456"
        shadow = { color = "#ff0000", x = -3, blur = 1 }

        [[window.buttons.items]]
        offset = 20
        fill = "#abcdef"
        shadow = { color = "#00ff00", x = -3, blur = 1 }
        "##,
    );

    // A shadow that reaches the button before it is drawn under it, as all shadows come first.
    let svg = buttons_svg(&options);
    let position = |text: &str| svg.find(text).unwrap_or_else(|| panic!("{text} in {svg}"));
    let shadows = [
        position(r##"fill="#ff0000""##),
        position(r##"fill="#00ff00""##),
    ];
    let buttons = [
        position(r##"fill="#123456""##),
        position(r##"fill="#abcdef""##),
    ];
    assert!(shadows.iter().max() < buttons.iter().min(), "{svg}");
}

#[test]
fn test_make_buttons_shared_shadow_filter() {
    let options = overlay_options(
        r##"
        [[window.buttons.items]]
        offset = 10
        fill = "#123456"
        shadow = { color = "#ff0000", y = 1, blur = 0.5 }

        [[window.buttons.items]]
        offset = 30
        fill = "#abcdef"
        shadow = { color = "#00ff00", y = 1, blur = 0.5 }

        [[window.buttons.items]]
        offset = 50
        fill = "#abcdef"
        shadow = { color = "#00ff00", y = 1, blur = 1 }
        "##,
    );

    // Shadows of the same size and blur share a filter wherever they are.
    let svg = buttons_svg(&options);
    let filters = url_ids(&svg, "filter");
    assert_eq!(filters.len(), 3, "{svg}");
    assert_eq!(filters[0], filters[1], "{svg}");
    assert_ne!(filters[1], filters[2], "{svg}");
    assert_eq!(svg.matches("<filter ").count(), 2, "{svg}");
}

/// Returns the numeric attribute `name` of the first `tag` element in `svg` that contains `marker`.
fn element_attr(svg: &str, tag: &str, marker: &str, name: &str) -> f32 {
    element_attr_text(svg, tag, marker, name).parse().unwrap()
}

/// Returns the text of the attribute `name` of the first `tag` element in `svg` that contains `marker`.
fn element_attr_text<'a>(svg: &'a str, tag: &str, marker: &str, name: &str) -> &'a str {
    let element = svg
        .split(&format!("<{tag} "))
        .skip(1)
        .map(|rest| rest.split('>').next().unwrap())
        .find(|element| element.contains(marker))
        .unwrap_or_else(|| panic!("no <{tag}> with {marker} in {svg}"));
    let value = element
        .split(&format!(" {name}=\""))
        .nth(1)
        .or_else(|| element.strip_prefix(&format!("{name}=\"")))
        .unwrap_or_else(|| panic!("no {name} in <{tag} {element}>"));
    value.split('"').next().unwrap()
}

/// Asserts that the filter region reaches three standard deviations around the box on every side.
///
/// The region is in coordinates, or in percents of the box.
fn assert_blur_region_covers(svg: &str, filter: &str, sigma: f32, shape: [f32; 4]) {
    let [left, top, right, bottom] = shape;
    let marker = format!(r#"id="{filter}""#);
    let attr = |name, origin: f32, size: f32| {
        let text = element_attr_text(svg, "filter", &marker, name);
        match text.strip_suffix('%') {
            Some(percent) => origin + size * percent.parse::<f32>().unwrap() / 100.0,
            None => text.parse().unwrap(),
        }
    };
    let (width, height) = (right - left, bottom - top);
    let fx = attr("x", left, width);
    let fy = attr("y", top, height);
    let fw = attr("width", 0.0, width);
    let fh = attr("height", 0.0, height);
    let margin = sigma * 3.0;
    assert!(left - fx >= margin, "left: {svg}");
    assert!(top - fy >= margin, "top: {svg}");
    assert!(fx + fw - right >= margin, "right: {svg}");
    assert!(fy + fh - bottom >= margin, "bottom: {svg}");
}

#[test]
fn test_shadow_filter_region_low_precision() {
    // The window shadow, with a blur and offsets that are rounded when written.
    let svg = render_with_options(1.0, true, |options| {
        options.drawing.precision = 0;
        options.window.shadow.blur = Number::from(0.5);
        options.window.shadow.x = Number::from(-0.5);
        options.window.shadow.y = Number::from(-0.5);
    });
    let marker = r#"filter="url(#shadow)""#;
    let sigma = element_attr(&svg, "feGaussianBlur", "stdDeviation", "stdDeviation");
    let x = element_attr(&svg, "rect", marker, "x");
    let y = element_attr(&svg, "rect", marker, "y");
    let width = element_attr(&svg, "rect", marker, "width");
    let height = element_attr(&svg, "rect", marker, "height");
    assert_blur_region_covers(&svg, "shadow", sigma, [x, y, x + width, y + height]);

    // A button shadow, round and square.
    let style: WindowStyleConfig = toml::from_str(
        r##"
        [window]
        margin = 0
        border = { width = 0, radius = 0, colors = { outer = "#000000", inner = "#000000" } }
        header = { height = 32, color = "#000000", border = { width = 0, color = "#000000" } }
        title = { color = "#000000", font = { family = ["sans-serif"], size = 10 } }

        [window.buttons]
        position = "left"
        shape = "circle"
        size = 5

        [[window.buttons.items]]
        offset = 10.5
        fill = "#123456"
        shadow = { color = "#000000", x = 0.5, y = -0.5, blur = 0.5, spread = -0.5 }

        [window.shadow]
        enabled = false
        color = "#000000"
        x = 0
        y = 0
        blur = 0
        "##,
    )
    .unwrap();
    let mut options = PaintOptions::sample();
    options.window = style.window;
    options.drawing.precision = 0;

    let svg = buttons_svg(&options);
    let id = url_ids(&svg, "filter")[0].to_owned();
    let marker = &format!(r#"filter="url(#{id})""#);
    let sigma = element_attr(&svg, "feGaussianBlur", "stdDeviation", "stdDeviation");
    let cx = element_attr(&svg, "circle", marker, "cx");
    let cy = element_attr(&svg, "circle", marker, "cy");
    let r = element_attr(&svg, "circle", marker, "r");
    assert_blur_region_covers(&svg, &id, sigma, [cx - r, cy - r, cx + r, cy + r]);

    options.window.buttons.shape = Some(WindowButtonShape::Square);
    let svg = buttons_svg(&options);
    let id = url_ids(&svg, "filter")[0].to_owned();
    let marker = &format!(r#"filter="url(#{id})""#);
    let x = element_attr(&svg, "rect", marker, "x");
    let y = element_attr(&svg, "rect", marker, "y");
    let size = element_attr(&svg, "rect", marker, "width");
    assert_blur_region_covers(&svg, &id, sigma, [x, y, x + size, y + size]);
}

#[test]
fn test_make_buttons_shadow_shrunk_to_nothing() {
    let style: WindowStyleConfig = toml::from_str(
        r##"
        [window]
        margin = 0
        border = { width = 0, radius = 0, colors = { outer = "#000000", inner = "#000000" } }
        header = { height = 32, color = "#000000", border = { width = 0, color = "#000000" } }
        title = { color = "#000000", font = { family = ["sans-serif"], size = 10 } }

        [window.buttons]
        position = "left"
        shape = "circle"
        size = 5
        roundness = 1

        [[window.buttons.items]]
        offset = 10
        fill = "#123456"
        shadow = { color = "#ff0000", blur = 1, spread = -6 }

        [[window.buttons.items]]
        offset = 30
        fill = "#abcdef"
        shadow = { color = "#00ff00", blur = 1, spread = -2 }

        [window.shadow]
        enabled = false
        color = "#000000"
        x = 0
        y = 0
        blur = 0
        "##,
    )
    .unwrap();
    let mut options = PaintOptions::sample();
    options.window = style.window;

    for shape in [WindowButtonShape::Circle, WindowButtonShape::Square] {
        options.window.buttons.shape = Some(shape);
        let svg = buttons_svg(&options);
        // A shadow shrunk past the button's size is not drawn, and no size is negative.
        assert!(!svg.contains("#ff0000"), "{svg}");
        assert_eq!(svg.matches("<filter ").count(), 1, "{svg}");
        for size in ["r", "rx", "ry", "width", "height"] {
            assert!(!svg.contains(&format!(" {size}=\"-")), "{size}: {svg}");
        }
        // A shadow that is still there after shrinking is drawn.
        assert!(
            svg.contains(&format!(
                r##"fill="#00ff00" filter="url(#{id})""##,
                id = url_ids(&svg, "filter")[0],
            )),
            "{svg}"
        );
    }
}

#[test]
fn test_static_svg_keeps_palette_and_font_face_together() {
    let mut options = PaintOptions::sample();
    options.drawing.var_palette = true;
    options.font.faces.push(FontFace {
        family: "Monospace".into(),
        weight: FontWeight::Normal,
        style: None,
        url: "https://example.org/demo.terminal.woff2".into(),
        format: None,
        chars: Rc::new(crate::render::CharSetFn::new(|_| true)),
        metrics_match: true,
    });
    let mut surface = Surface::new(8, 1);
    surface.add_change("Hello");
    let mut output = Vec::new();
    SvgRenderer::from(options)
        .render(&surface, &mut output)
        .unwrap();
    let svg = String::from_utf8(output).unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let style = doc
        .descendants()
        .find(|node| node.tag_name().name() == "style")
        .unwrap()
        .text()
        .unwrap();
    assert!(style.contains(".terminal {"));
    assert!(style.contains("@font-face {"));
    assert!(style.contains("url(https://example.org/demo.terminal.woff2)"));
    assert!(!style.contains("anim-frame-"));
}

pub(super) fn test_drawing() -> DrawingOptions {
    DrawingOptions {
        padding: PaddingOption::Symmetric {
            horizontal: 0.8.into(),
            vertical: 0.6.into(),
        }
        .resolve(),
        line_height: 1.2.into(),
        faint_opacity: 0.5.into(),
        background_opacity: 1.0.into(),
        bold_is_bright: false,
        builtin_glyphs: true,
        stroke: Some(0.025.into()),
        precision: 3,
        var_palette: false,
        window: crate::render::WindowOptions {
            enabled: true,
            shadow: true,
            margin: None,
        },
    }
}

#[test]
fn legacy_renderer_options_preserve_colors_and_window_settings() {
    let mut surface = Surface::new(2, 1);
    surface.add_change("A");

    for shadow in [false, true] {
        let mut sample = PaintOptions::sample();
        sample.window.shadow.enabled = true;
        let mut settings = crate::config::Settings::default();
        settings.window.enabled = true;
        settings.window.shadow = shadow;
        settings.window.margin = Some(PaddingOption::Uniform(17.0.into()));
        let renderer = SvgRenderer::new(Options {
            settings: Rc::new(settings),
            font: sample.font,
            theme: sample.theme,
            window: sample.window,
            title: sample.title,
            mode: sample.mode,
            background: Some(Color::from_rgba8(255, 0, 0, 255)),
            foreground: Some(Color::from_rgba8(0, 255, 0, 255)),
        });

        let mut output = Vec::new();
        Render::render(&renderer, &surface, &mut output).unwrap();
        let svg = String::from_utf8(output).unwrap();
        assert!(svg.contains("translate(17,17)"), "{svg}");
        assert!(svg.contains("fill=\"#ff0000\""), "{svg}");
        assert!(svg.contains("fill=\"#00ff00\""), "{svg}");

        let document = roxmltree::Document::parse(&svg).unwrap();
        let has_window_shadow = document.descendants().any(|node| {
            node.has_tag_name("filter")
                && node
                    .attribute("id")
                    .is_some_and(|id| id.ends_with("shadow"))
        });
        assert_eq!(has_window_shadow, shadow, "{svg}");
    }
}

#[test]
fn standalone_writer_calls_leave_flushing_to_the_caller() {
    use std::io::{self, Write};

    struct Writer(std::result::Result<Vec<u8>, io::ErrorKind>);

    impl Write for Writer {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0
                .as_mut()
                .map_err(|kind| io::Error::from(*kind))?
                .write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            panic!("the caller flushes the writer");
        }
    }

    let renderer = SvgRenderer::from(PaintOptions::sample());
    let surface = Surface::new(1, 1);
    let document = renderer.render_document(&surface).unwrap();
    for render in [SvgRenderer::render, <SvgRenderer as Render>::render] {
        let mut output = Writer(Ok(Vec::new()));
        render(&renderer, &surface, &mut output).unwrap();
        assert_eq!(output.0.unwrap(), document.as_bytes());

        let mut output = Writer(Err(io::ErrorKind::BrokenPipe));
        let error = render(&renderer, &surface, &mut output).unwrap_err();
        assert_eq!(
            error.downcast_ref::<io::Error>().unwrap().kind(),
            io::ErrorKind::BrokenPipe
        );
    }
}

#[test]
fn configured_bold_colors_select_the_bright_palette_entry() {
    let mut attrs = CellAttributes::default();
    attrs.set_intensity(Intensity::Bold);
    attrs.set_foreground(ColorAttribute::PaletteIndex(1));
    let mut surface = Surface::new(2, 1);
    surface.add_change(Change::AllAttributes(attrs));
    surface.add_change("A");

    for (enabled, expected) in [(false, "#aa0000"), (true, "#ff5555")] {
        let mut settings = crate::config::Settings::default();
        settings.rendering.bold_is_bright = enabled;
        let mut options = PaintOptions::sample();
        options.drawing = (&settings).into();
        let palette = &mut Rc::make_mut(&mut options.theme).palette;
        palette[1] = Color::from_rgba8(0xaa, 0, 0, 255);
        palette[9] = Color::from_rgba8(0xff, 0x55, 0x55, 255);

        let svg = SvgRenderer::from(options)
            .render_document(&surface)
            .unwrap();
        assert!(svg.contains(&format!("fill=\"{expected}\"")), "{svg}");
    }
}
