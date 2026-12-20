use super::super::tests::Sample;
use super::*;
use crate::theme::Palette;
use itertools::Itertools;
use termwiz::surface::Change;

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
    let layers = paint(
        &options,
        &options.theme.bg,
        &options.theme.fg,
        &surface,
        None,
        None,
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
    let layers = paint(
        &options,
        &options.theme.bg,
        &options.theme.fg,
        &surface,
        None,
        None,
    )
    .unwrap();
    let svg = layers.screen.into_svg(true, None).to_string();
    assert!(svg.contains("Z M"), "{svg}");
}

#[test]
fn path_supports_diagonal_segments() {
    let mut path = String::new();
    build_svg_path(&mut path, &[(0, 0), (2, 3)], |x| x as f32, |y| y as f32);
    assert_eq!(path, "M0,0 2,3 Z");
}

#[test]
fn bright_foreground_resolves_already_bright_palette_entries() {
    let options = PaintOptions::sample();
    let mut palette = PaletteBuilder::new(options.theme.bg, options.theme.fg, options.theme, true);
    assert_eq!(
        palette
            .bright_fg(ColorAttribute::PaletteIndex(9))
            .to_string(),
        "var(--c-9)"
    );
}
