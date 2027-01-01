use super::*;
use crate::render::{FontFace, PaintOptions, tests::Sample};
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
        unicode_range: None,
        metrics_match: true,
    })
    .into();
    let css = collect_font_faces(&options.font, HashSet::from([0, 1])).unwrap();
    assert!(css[0].contains("font-weight: bold"));
    assert!(css[0].contains("font-style: oblique"));
    assert!(css[1].contains("font-weight: 500"));
}
