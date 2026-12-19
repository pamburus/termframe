// std imports
use std::rc::Rc;

// local imports
use super::*;
use crate::{
    config::{Settings, mode::Mode, winstyle::WindowStyleConfig},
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
    let timing = svg::Timing {
        durations: vec![1.0],
        crossfade: 0.0,
    };
    let svg = svg::render(&capture_events(&[(0.0, "x")]), &timing, &options).unwrap();
    assert!(svg.contains("界é.cast"), "{svg}");
    assert_well_formed(&svg);
}

#[test]
fn writing_svg_reports_a_deferred_output_error() {
    struct FailsOnFlush(Vec<u8>);

    impl Write for FailsOnFlush {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }

    let mut output = FailsOnFlush(Vec::new());
    let error = write_svg(&mut output, b"<svg/>").unwrap_err();
    assert_eq!(output.0, b"<svg/>");
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
}
