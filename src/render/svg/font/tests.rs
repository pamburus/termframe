use super::super::tests::Sample;
use super::*;
use crate::render::PaintOptions;
use std::rc::Rc;

#[test]
fn declares_the_weights_and_styles_of_used_faces() {
    let mut options = PaintOptions::sample();
    options.font.faces = [
        (FontWeight::Bold, FontStyle::Oblique),
        (FontWeight::Fixed(500), FontStyle::Normal),
    ]
    .map(|(weight, style)| FontFace {
        family: "Fixture".into(),
        weight,
        style: Some(style),
        url: "file:///fixture.woff2".into(),
        format: None,
        chars: Rc::new(HashSet::from(['A'])),
        metrics_match: true,
    })
    .into();
    let css = collect_font_faces(&options.font, HashSet::from([0, 1])).unwrap();
    assert!(css[0].contains("font-weight: bold"));
    assert!(css[0].contains("font-style: oblique"));
    assert!(css[1].contains("font-weight: 500"));
}

#[test]
fn matches_overlapping_font_weight_ranges() {
    let face = FontFace {
        family: "Fixture".into(),
        weight: FontWeight::Variable(300, 600),
        style: None,
        url: "file:///fixture.woff2".into(),
        format: None,
        chars: Rc::new(HashSet::from(['A'])),
        metrics_match: true,
    };
    assert!(match_font_face(
        &face,
        Some(FontWeight::Fixed(400)),
        None,
        'A'
    ));
    assert!(!match_font_face(
        &face,
        Some(FontWeight::Variable(700, 900)),
        None,
        'A'
    ));
}

#[test]
fn uses_the_maximum_variable_weight_in_svg_attributes() {
    assert_eq!(svg_weight(FontWeight::Normal), "normal");
    assert_eq!(svg_weight(FontWeight::Variable(300, 600)), "600");
}
