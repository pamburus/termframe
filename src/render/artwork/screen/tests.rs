use super::*;
use crate::render::tests::Sample;
use termwiz::surface::Change;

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
fn paints_wide_text_and_underline_styles() {
    let mut surface = Surface::new(20, 2);
    for underline in [
        Underline::Double,
        Underline::Curly,
        Underline::Dotted,
        Underline::Dashed,
    ] {
        let mut attrs = CellAttributes::default();
        attrs.set_underline(underline);
        surface.add_change(Change::AllAttributes(attrs));
        surface.add_change(Change::Text("界".into()));
    }

    let mut options = PaintOptions::sample();
    options.font.weights.normal = FontWeight::Fixed(450);
    let (layers, _) = paint(
        &options,
        &options.theme.bg,
        &options.theme.fg,
        &surface,
        None,
        crate::font::find_matching_font,
    )
    .unwrap();
    let svg = layers.screen.into_svg(true, None).to_string();
    assert!(svg.contains("font-weight=\"450\""));
    for style in ["double", "wavy", "dotted", "dashed"] {
        assert!(svg.contains(&format!("text-decoration-style=\"{style}\"")));
    }
}

#[test]
fn paints_background_with_an_inner_contour() {
    let mut surface = Surface::new(3, 3);
    let mut background = CellAttributes::default();
    background.set_background(ColorAttribute::PaletteIndex(1));
    surface.add_changes(vec![
        Change::AllAttributes(background.clone()),
        Change::Text("aaa\r\nb".into()),
        Change::AllAttributes(CellAttributes::default()),
        Change::Text(" ".into()),
        Change::AllAttributes(background),
        Change::Text("b\r\nccc".into()),
    ]);
    let options = PaintOptions::sample();
    let (layers, _) = paint(
        &options,
        &options.theme.bg,
        &options.theme.fg,
        &surface,
        None,
        crate::font::find_matching_font,
    )
    .unwrap();
    let svg = layers.screen.into_svg(true, None).to_string();
    assert!(svg.contains("Z M"), "{svg}");
}

#[test]
fn paints_mixed_glyphs_with_fallback_faces() {
    use crate::render::{CharSetFn, FontFace};
    use std::rc::Rc;

    let mut surface = Surface::new(8, 2);
    surface.add_change(Change::Text("a\u{301}界─zXz\r\na\u{301}界─zXz".into()));
    let mut options = PaintOptions::sample();
    options.font.family = vec!["primary".into(), "fallback".into()];
    options.font.faces = [("primary", false, true), ("fallback", true, false)]
        .into_iter()
        .map(|(family, fallback, metrics_match)| FontFace {
            family: family.into(),
            weight: FontWeight::Normal,
            style: None,
            url: String::new(),
            format: None,
            chars: Rc::new(CharSetFn::new(move |ch| {
                matches!(ch, '界' | 'X') == fallback
            })),
            unicode_range: None,
            metrics_match,
        })
        .collect();

    let (layers, _) = paint(
        &options,
        &options.theme.bg,
        &options.theme.fg,
        &surface,
        None,
        crate::font::find_matching_font,
    )
    .unwrap();
    assert_eq!(layers.font_faces, HashSet::from([0, 1]));
    let svg = layers.screen.into_svg(true, None).to_string();
    let document = roxmltree::Document::parse(&svg).unwrap();
    let fw = options.font.metrics.width.r2p(options.drawing.precision);
    let constrained: Vec<_> = document
        .descendants()
        .filter(|node| node.has_tag_name("text") && node.attribute("textLength").is_some())
        .map(|node| {
            let text: String = node
                .descendants()
                .filter(|child| child.is_text())
                .filter_map(|child| child.text())
                .collect();
            (node.attribute("x").unwrap(), text.trim().to_owned())
        })
        .collect();
    let wide_x = format!("{fw}em");
    let fallback_x = format!("{}em", (5.0 * fw).r2p(options.drawing.precision));
    assert_eq!(
        constrained,
        [
            (wide_x.as_str(), "界".into()),
            (fallback_x.as_str(), "X".into()),
            (wide_x.as_str(), "界".into()),
            (fallback_x.as_str(), "X".into()),
        ],
        "{svg}"
    );
    assert_eq!(svg.matches("a\u{301}").count(), 2, "{svg}");
    assert!(!svg.contains('─'), "{svg}");
    assert!(svg.contains("<path"), "{svg}");
}

#[test]
fn keeps_cell_length_when_an_installed_family_can_precede_the_configured_match() {
    let mut surface = Surface::new(5, 1);
    surface.add_change(Change::Text("iWiW".into()));
    let mut options = PaintOptions::sample();
    options.font.family = vec!["Installed Primary".into(), "Fixture Mono".into()];
    options.font.faces.push(crate::font::FontFace {
        family: "Fixture Mono".into(),
        weight: FontWeight::Normal,
        style: None,
        url: String::new(),
        format: None,
        chars: std::rc::Rc::new(HashSet::from(['i', 'W'])),
        unicode_range: None,
        metrics_match: true,
    });
    let (layers, _) = paint(
        &options,
        &options.theme.bg,
        &options.theme.fg,
        &surface,
        None,
        crate::font::find_matching_font,
    )
    .unwrap();
    let svg = layers.screen.into_svg(true, None).to_string();
    let document = roxmltree::Document::parse(&svg).unwrap();
    let run = document
        .descendants()
        .find(|node| node.attribute("textLength").is_some())
        .unwrap();
    assert_eq!(
        run.attribute("textLength"),
        Some(format!("{}em", 4.0 * options.font.metrics.width).as_str())
    );
    assert!(
        run.descendants()
            .any(|node| node.is_text() && node.text() == Some("iWiW"))
    );
}

#[test]
fn a_cell_with_split_font_coverage_has_its_own_grid_extent() {
    use crate::render::FontFace;
    use std::rc::Rc;

    let mut surface = Surface::new(3, 1);
    surface.add_change(Change::Text("بب\u{64e}ب".into()));
    let mut options = PaintOptions::sample();
    for chars in [HashSet::from(['ب']), HashSet::from(['\u{64e}'])] {
        options.font.faces.push(FontFace {
            family: options.font.family[0].clone(),
            weight: FontWeight::Normal,
            style: None,
            url: String::new(),
            format: None,
            chars: Rc::new(chars),
            unicode_range: None,
            metrics_match: true,
        });
    }
    let (layers, _) = paint(
        &options,
        &options.theme.bg,
        &options.theme.fg,
        &surface,
        None,
        crate::font::find_matching_font,
    )
    .unwrap();
    let svg = layers.screen.into_svg(true, None).to_string();
    let document = roxmltree::Document::parse(&svg).unwrap();
    let spans = document
        .descendants()
        .filter(|node| node.has_tag_name("tspan"))
        .collect::<Vec<_>>();
    assert_eq!(spans.len(), 3);
    assert_eq!(spans[1].text(), Some("ب\u{64e}"));
    assert_eq!(spans[1].attribute("textLength"), Some("0.6em"));
    assert_eq!(spans[0].parent(), spans[1].parent());
    assert_eq!(spans[1].parent(), spans[2].parent());
}

#[test]
fn indexed_line_preserves_wide_cell_columns() {
    let mut surface = Surface::new(4, 1);
    surface.add_change(Change::Text("a界b".into()));
    let lines = surface.screen_lines();
    let line = IndexedLine::new(&lines[0]);

    assert_eq!(line.get_cell(3).unwrap().str(), "b");
    assert!(line.get_cell(2).is_none());
    assert_eq!(line.get_cell(1).unwrap().width(), 2);
    assert_eq!(line.get_cell(0).unwrap().str(), "a");
    assert!(line.get_cell(4).is_none());
}
