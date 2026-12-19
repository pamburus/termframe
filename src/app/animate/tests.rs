// std imports
use std::rc::Rc;

// local imports
use super::*;
use crate::{
    config::{Settings, mode::Mode, winstyle::WindowStyleConfig},
    render,
    testing::*,
};

#[test]
fn default_title_uses_file_name() {
    assert_eq!(
        default_title(&Input::File("/tmp/demo.cast".into())),
        Some("demo.cast".to_owned())
    );
    assert_eq!(default_title(&Input::File("/".into())), None);
    assert_eq!(default_title(&Input::Stdin), None);
}

#[test]
fn default_title_drops_xml_invalid_characters_in_the_svg() {
    let options = render::Options {
        settings: Rc::new(Settings::default()),
        font: test_font(),
        theme: Rc::new(test_theme()),
        window: WindowStyleConfig::default().window,
        title: default_title(&Input::File("界\u{1}é\u{ffff}.cast".into())),
        mode: Mode::Dark,
        background: None,
        foreground: None,
    };
    let timing = svg::animation::Timing {
        durations: vec![1.0],
        crossfade: 0.0,
    };
    let svg = svg::animation::render(&capture_events(&[(0.0, "x")]), &timing, &options).unwrap();
    assert!(svg.contains("界é.cast"), "{svg}");
    assert_well_formed(&svg);
}
