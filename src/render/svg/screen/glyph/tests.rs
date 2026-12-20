use super::super::super::tests::Sample;
use super::*;
use crate::render::PaintOptions;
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
    assert_eq!(clusters.len(), 2);

    let cluster = &clusters[0];
    assert_eq!(cluster.width, 2);
    assert_eq!(&cluster.text, "a ");
    let subclusters =
        subdivide(line, cluster, &options.font, options.drawing.builtin_glyphs).collect_vec();
    assert_eq!(subclusters.len(), 1);
    assert_eq!(subclusters[0].0, "a ");
    assert_eq!(subclusters[0].1, 0..2);

    let cluster = &clusters[1];
    assert_eq!(cluster.width, 3);
    assert_eq!(&cluster.text, "   ");
    let subclusters =
        subdivide(line, cluster, &options.font, options.drawing.builtin_glyphs).collect_vec();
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

    let subclusters = subdivide(
        line,
        &clusters[0],
        &options.font,
        options.drawing.builtin_glyphs,
    )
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
    assert_eq!(clusters.len(), 2);

    let cluster = &clusters[0];
    assert_eq!(cluster.width, 2);
    assert_eq!(&cluster.text, "◌́ ");
    let subclusters =
        subdivide(line, cluster, &options.font, options.drawing.builtin_glyphs).collect_vec();
    assert_eq!(subclusters.len(), 1);
    assert_eq!(subclusters[0].0, "◌\u{301} ");
    assert_eq!(subclusters[0].1, 0..2);
}

#[test]
fn path_supports_diagonal_segments() {
    let mut path = String::new();
    build_svg_path(&mut path, &[(0, 0), (2, 3)], |x| x as f32, |y| y as f32);
    assert_eq!(path, "M0,0 2,3 Z");
}
