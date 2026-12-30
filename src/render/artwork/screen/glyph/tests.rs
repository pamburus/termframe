use super::*;
use crate::font::find_matching_font;
use crate::render::PaintOptions;
use crate::render::tests::Sample;
use itertools::Itertools;
use termwiz::surface::{Change, Surface};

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
    let indexed = IndexedLine::new(line);
    assert_eq!(clusters.len(), 2);

    let cluster = &clusters[0];
    assert_eq!(cluster.width, 2);
    assert_eq!(&cluster.text, "a ");
    let subclusters = subdivide(
        &indexed,
        cluster,
        &options.font,
        options.drawing.builtin_glyphs,
        find_matching_font,
    )
    .collect_vec();
    assert_eq!(subclusters.len(), 1);
    assert_eq!(subclusters[0].text, "a ");
    assert_eq!(subclusters[0].range, 0..2);

    let cluster = &clusters[1];
    assert_eq!(cluster.width, 3);
    assert_eq!(&cluster.text, "   ");
    let subclusters = subdivide(
        &indexed,
        cluster,
        &options.font,
        options.drawing.builtin_glyphs,
        find_matching_font,
    )
    .collect_vec();
    assert_eq!(subclusters.len(), 1);
    assert_eq!(subclusters[0].text, "   ");
    assert_eq!(subclusters[0].range, 2..5);
}

#[test]
fn test_subclusters_skip_builtin_glyphs() {
    let mut surface = Surface::new(6, 1);
    surface.add_change(Change::Text("a─b▌█c".into()));
    let options = PaintOptions::sample();

    let lines = surface.screen_lines();
    let line = &lines[0];
    let clusters = line.cluster(None);
    let indexed = IndexedLine::new(line);
    assert_eq!(clusters.len(), 1);

    let subclusters = subdivide(
        &indexed,
        &clusters[0],
        &options.font,
        options.drawing.builtin_glyphs,
        find_matching_font,
    )
    .collect_vec();
    let subclusters = subclusters
        .into_iter()
        .map(|part| (part.text, part.range))
        .collect_vec();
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
    let indexed = IndexedLine::new(line);
    assert_eq!(clusters.len(), 2);

    let cluster = &clusters[0];
    assert_eq!(cluster.width, 2);
    assert_eq!(&cluster.text, "◌́ ");
    let subclusters = subdivide(
        &indexed,
        cluster,
        &options.font,
        options.drawing.builtin_glyphs,
        find_matching_font,
    )
    .collect_vec();
    assert_eq!(subclusters.len(), 1);
    assert_eq!(subclusters[0].text, "◌\u{301} ");
    assert_eq!(subclusters[0].range, 0..2);
}

#[test]
fn path_supports_diagonal_segments() {
    let mut path = String::new();
    build_svg_path(&mut path, &[(0, 0), (2, 3)], |x| x as f32, |y| y as f32);
    assert_eq!(path, "M0,0 2,3 Z");
}

#[test]
fn draws_centered_filled_and_hollow_geometric_outlines_without_stroke() {
    use super::super::palette::ColorStyleId;

    let mut surface = Surface::new(4, 1);
    surface.add_change(Change::Text("⬝⬞".into()));
    let mut drawing = PaintOptions::sample().drawing;
    drawing.builtin_glyphs = true;
    drawing.stroke = None;
    let cell = glyphs::Cell {
        width: 0.6,
        height: 1.2,
    };
    let svg = build_glyph_group(
        &[IndexedLine::new(&surface.screen_lines()[0])],
        4,
        cell,
        &drawing,
        |_| (ColorStyle::Themed(ColorStyleId::DefaultForeground), 1.0),
    )
    .unwrap()
    .to_string();

    assert!(
        svg.contains(r#"<path d="M0 182V0H182V182Z" fill="var(--fg)" transform="translate(0.209,0.509) scale(0.001)"/>"#),
        "{svg}"
    );
    assert!(
        svg.contains(r#"<path d="M0 182V0H182V182ZM37 145H145V37H37Z" fill="var(--fg)" transform="translate(0.809,0.509) scale(0.001)"/>"#),
        "{svg}"
    );
}
