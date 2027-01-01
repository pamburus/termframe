use crate::render::svg::SvgRenderer;
// std imports
use std::{collections::HashMap, rc::Rc, time::Duration};

// local imports
use super::*;
use crate::{
    Convert,
    animation::{self, CaptureOptions},
    config::{
        VarPalette,
        mode::Mode,
        winstyle::{Window, WindowStyleConfig},
    },
    render::FontOptions,
    testing::*,
    theme::Theme,
};

fn assemble(frames: &[RenderedSvg], durations: &[f64]) -> Result<String> {
    let playback = Playback::new(frames.len(), durations, 0.0)?;
    super::assemble(frames.to_vec(), &playback, &[], None, None, None)
}

fn frame(width: f32, height: f32, body: &str) -> RenderedSvg {
    RenderedSvg {
        document: svgkit::Document::new()
            .set("width", width)
            .set("height", height)
            .add(svgkit::node::Text::new(body)),
        size: (width, height),
    }
}

#[test]
fn assemble_single_frame_is_static() {
    let svg = assemble(&[frame(20.0, 10.0, "x")], &[1.0]).unwrap();
    assert!(svg.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(svg.contains("viewBox=\"0 0 20 10\""));
    assert!(svg.contains(
        "@keyframes f0 { 0%,100% { opacity: 1; visibility: visible; pointer-events: auto } }"
    ));
    assert!(svg.contains("animation:f0 1s steps(1,end) infinite"));
    assert!(!svg.contains("@keyframes f1"));
}

#[test]
fn assemble_orders_frames_by_share_of_timeline() {
    let frames = vec![
        frame(10.0, 5.0, "a"),
        frame(10.0, 5.0, "b"),
        frame(10.0, 5.0, "c"),
    ];
    let svg = assemble(&frames, &[1.0, 1.0, 2.0]).unwrap();
    assert!(svg.contains("@keyframes f0 { 0%,25% { opacity: 1; visibility: visible; pointer-events: auto } 25%,100% { opacity: 0; visibility: hidden; pointer-events: none } }"));
    assert!(svg.contains(
        "@keyframes f1 { 0%,25% { opacity: 0; visibility: hidden; pointer-events: none } 25%,50% { opacity: 1; visibility: visible; pointer-events: auto } 50%,100% { opacity: 0; visibility: hidden; pointer-events: none } }"
    ));
    assert!(svg.contains("@keyframes f2 { 0%,50% { opacity: 0; visibility: hidden; pointer-events: none } 50%,100% { opacity: 1; visibility: visible; pointer-events: auto } }"));
    assert!(svg.contains("animation:f0 4s"));
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let frames: Vec<_> = doc
        .root_element()
        .children()
        .filter(|node| node.has_tag_name("g"))
        .map(|group| group.first_element_child().unwrap().text().unwrap().trim())
        .collect();
    assert_eq!(frames, ["a", "b", "c"]);
}

#[test]
fn assemble_rejects_empty_input() {
    let error = assemble(&[], &[]).unwrap_err();
    assert!(error.to_string().contains("no frames"));
}

#[test]
fn assemble_rejects_invalid_durations() {
    for duration in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let error = assemble(&[frame(1.0, 1.0, "")], &[duration]).unwrap_err();
        assert!(error.to_string().contains("durations must be finite"));
    }
}

#[test]
fn assemble_declares_reduced_motion_fallback() {
    let svg = assemble(&[frame(10.0, 5.0, ""), frame(10.0, 5.0, "")], &[1.0, 1.0]).unwrap();
    assert!(
        svg.contains("@media (prefers-reduced-motion: reduce){.frame{animation:none !important;")
    );
    assert!(svg.contains(".frame:last-of-type{opacity:1;visibility:visible;pointer-events:auto}"));
}

#[test]
fn assemble_handles_large_durations() {
    let svg = assemble(&[frame(10.0, 5.0, "")], &[3600.0]).unwrap();
    assert!(svg.contains("animation:f0 3600s"));
}

/// Options of an animation, as the use case derives them from the settings.
struct Options {
    drawing: render::DrawingOptions,
    theme: Rc<Theme>,
    window: Window,
    mode: Mode,
    title: Option<String>,
    max_idle: Duration,
    crossfade: f64,
}

/// Renders the capture with frame durations capped at `max_idle`.
fn render(capture: &Capture, options: &Options, font: FontOptions) -> Result<String> {
    let timing = Timing {
        durations: capture.durations(options.max_idle),
        crossfade: options.crossfade,
    };
    let playback = CapturedPlayback::new(&capture.frames, &timing.durations, timing.crossfade)?;
    super::render_paint_playback(&playback, renderer_options(options, font))
}

fn renderer_options(options: &Options, font: FontOptions) -> render::PaintOptions {
    render::PaintOptions {
        drawing: options.drawing.clone(),
        font,
        theme: options.theme.clone(),
        window: options.window.clone(),
        title: options.title.clone(),
        mode: options.mode,
    }
}

#[test]
fn still_and_captured_screens_paint_the_same_text_and_background() {
    let input = "\x1b]10;#00ff00\x07\x1b]11;#ff0000\x07A";
    let capture = capture_events(&[(0.0, input)]);
    let (cols, rows) = capture.frames[0].screen.dimensions();
    let mut terminal = crate::term::Terminal::new(crate::term::Options {
        cols: Some(cols.try_into().unwrap()),
        rows: Some(rows.try_into().unwrap()),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });
    terminal.feed(input.as_bytes(), std::io::sink()).unwrap();

    let mut options = test_render_options();
    options.drawing.background_opacity = 0.5.into();
    let still = SvgRenderer::from(renderer_options(&options, test_font()))
        .render_screen(terminal.screen())
        .unwrap();
    let animated = render(&capture, &options, test_font()).unwrap();

    let paint = |svg: &str| {
        let doc = roxmltree::Document::parse(svg).unwrap();
        let mut elements: Vec<_> = doc
            .descendants()
            .filter(|node| node.has_tag_name("text") || node.has_tag_name("rect"))
            .map(|node| {
                let mut attrs: Vec<_> = node
                    .attributes()
                    .filter(|attr| !matches!(attr.name(), "id" | "class"))
                    .map(|attr| (attr.name().to_owned(), attr.value().to_owned()))
                    .collect();
                attrs.sort();
                let text: String = node
                    .descendants()
                    .filter(|child| child.is_text())
                    .filter_map(|child| child.text())
                    .map(str::trim)
                    .collect();
                (node.tag_name().name().to_owned(), attrs, text)
            })
            .collect();
        elements.sort();
        elements
    };
    assert_eq!(paint(&still), paint(&animated));
}

fn test_render_options() -> Options {
    let mut drawing = crate::render::tests::test_drawing();
    drawing.window.enabled = false;
    Options {
        drawing,
        theme: Rc::new(test_theme()),
        window: WindowStyleConfig::default().window,
        mode: Mode::Dark,
        title: Some("test title".to_owned()),
        max_idle: Duration::from_millis(1000),
        crossfade: 0.0,
    }
}

fn frame_parts(svg: &str) -> Vec<&str> {
    svg.split("<g class=\"frame ").skip(1).collect::<Vec<_>>()
}

#[test]
fn render_capture_uses_each_frames_colors() {
    let capture = capture_events(&[
        (0.0, "\x1b]10;#00ff00\x07A"),
        (0.2, "\x1b]10;#ff00ff\x07\x1b]11;#ff0000\x07"),
        (0.4, "\x1b]10;#00ff00\x07\x1b]11;#101010\x07"),
    ]);
    for window in [false, true] {
        for crossfade in [0.0, 0.1] {
            let mut options = test_render_options();
            options.drawing.window.enabled = window;
            options.drawing.window.shadow = true;
            options.window.shadow.enabled = true;
            options.drawing.background_opacity = 0.5.into();
            options.crossfade = crossfade;
            let svg = render(&capture, &options, test_font()).unwrap();
            let frames = frame_parts(&svg);

            assert_eq!(frames.len(), 3);
            for (frame, fg) in frames.iter().zip(["#00ff00", "#ff00ff", "#00ff00"]) {
                assert!(frame.contains(fg), "{frame}");
            }
            let document = roxmltree::Document::parse(&svg).unwrap();
            let mut underlays = Vec::new();
            for (index, bg) in ["#101010", "#ff0000", "#101010"].into_iter().enumerate() {
                let class = format!("frame anim-frame-{index}");
                let frame = document
                    .descendants()
                    .find(|node| node.attribute("class") == Some(&class))
                    .unwrap();
                let artwork = if window && crossfade == 0.0 {
                    let href = frame
                        .descendants()
                        .find(|node| node.has_tag_name("use"))
                        .unwrap()
                        .attribute("href")
                        .unwrap();
                    underlays.push(href);
                    document
                        .descendants()
                        .find(|node| node.attribute("id") == href.strip_prefix('#'))
                        .unwrap()
                } else {
                    frame
                };
                assert!(
                    artwork.descendants().any(|node| {
                        node.attribute("fill") == Some(bg)
                            && node.attribute("fill-opacity") == Some("0.5")
                    }),
                    "frame {index} is missing its translucent background {bg}"
                );
            }
            if window && crossfade == 0.0 {
                assert_eq!(underlays[0], underlays[2]);
                assert_ne!(underlays[0], underlays[1]);
            }
            assert_well_formed(&svg);
            if window {
                assert!(svg.contains("id=\"anim-window-101010-"));
                assert_eq!(svg.contains("id=\"anim-window-ff0000-"), crossfade == 0.0);
                let ids: HashSet<_> = document
                    .descendants()
                    .filter_map(|n| n.attribute("id"))
                    .collect();
                assert_eq!(
                    ids.len(),
                    document
                        .descendants()
                        .filter_map(|n| n.attribute("id"))
                        .count()
                );
            }
        }
    }
}

#[test]
fn render_capture_renders_window_title() {
    let mut options = test_render_options();
    options.drawing.window.enabled = true;

    let capture = capture_events(&[(0.0, "hello")]);
    let svg = render(&capture, &options, test_font()).unwrap();

    assert!(svg.contains("test title"));
    assert_well_formed(&svg);
}

#[test]
fn render_capture_renders_full_pipeline() {
    let capture = capture_events(&[(0.0, "hello"), (1.0, "world")]);
    let options = test_render_options();
    let svg = render(&capture, &options, test_font()).unwrap();

    assert_eq!(frame_parts(&svg).len(), 2);
    assert!(svg.contains("hello"));
    assert!(svg.contains("world"));
    assert!(svg.contains("prefers-reduced-motion"));
    assert!(svg.contains("animation:f0 2s"));
    assert!(svg.contains("font-family=\"monospace\""));
    assert_well_formed(&svg);
    assert_eq!(render(&capture, &options, test_font()).unwrap(), svg);
}

#[test]
fn render_capture_honors_start_time() {
    let theme = test_theme();
    let env = HashMap::new();
    let capture = animation::capture(
        &recording(&[(0.0, "one"), (0.5, "two"), (1.0, "three")]),
        &CaptureOptions {
            background: theme.bg.convert(),
            foreground: theme.fg.convert(),
            env: &env,
            fps: FPS.try_into().unwrap(),
            max_capture_bytes: u64::MAX,
            start_at: 0.5,
        },
    )
    .unwrap();
    let svg = render(&capture, &test_render_options(), test_font()).unwrap();

    assert_eq!(frame_parts(&svg).len(), 2);
    assert!(svg.contains("two"));
    assert!(svg.contains("three"));
}

#[test]
fn render_capture_handles_empty_recording() {
    let capture = capture_events(&[]);
    let svg = render(&capture, &test_render_options(), test_font()).unwrap();

    assert_eq!(frame_parts(&svg).len(), 1);
    assert_well_formed(&svg);
}

#[test]
fn assemble_rejects_overflowing_durations() {
    let frames = vec![frame(10.0, 5.0, ""), frame(10.0, 5.0, "")];
    let error = assemble(&frames, &[f64::MAX, f64::MAX]).unwrap_err();
    assert!(error.to_string().contains("no measurable duration"));
}

#[test]
fn render_capture_uses_each_frames_foreground() {
    let capture = capture_events(&[(0.0, "A"), (0.2, "\x1b]10;#00ff00\x07"), (0.4, "B")]);
    let svg = render(&capture, &test_render_options(), test_font()).unwrap();
    let frames = frame_parts(&svg);

    assert_eq!(frames.len(), 3);
    assert!(frames[0].contains("#e0e0e0"));
    assert!(frames[1].contains("#00ff00"));
    assert!(frames[2].contains("#00ff00"));
}

#[test]
fn render_capture_scopes_var_palette_per_frame() {
    let mut options = test_render_options();
    options.drawing.var_palette = VarPalette::Stylesheet;

    let capture = capture_events(&[
        (0.0, "A"),
        (0.2, "\x1b]11;#ff0000\x07\x1b]10;#00ff00\x07"),
        (0.4, "B"),
    ]);
    let svg = render(&capture, &options, test_font()).unwrap();
    let frames = frame_parts(&svg);

    assert_eq!(frames.len(), 3);
    let rule = |scope: &str| svg.split_once(scope).unwrap().1.split_once('}').unwrap().0;
    let first = rule(".anim-frame-0 .terminal {");
    let second = rule(".anim-frame-1 .terminal {");
    assert!(!first.contains("--fg: #00ff00;"));
    assert!(second.contains("--fg: #00ff00;"));
    assert!(second.contains("--bg: #ff0000;"));
    assert!(!svg.contains("\n.terminal {"));
    assert_well_formed(&svg);
}

#[test]
fn inline_palettes_follow_frame_color_changes() {
    let capture = capture_events(&[(0.0, "A"), (0.2, "\x1b]11;#ff0000\x07\x1b]10;#00ff00\x07")]);
    let mut options = test_render_options();
    options.drawing.var_palette = VarPalette::Inline;
    let svg = render(&capture, &options, test_font()).unwrap();
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let styles: Vec<_> = doc
        .descendants()
        .filter(|node| node.attribute("class") == Some("terminal"))
        .map(|node| node.attribute("style").unwrap())
        .collect();
    assert_eq!(styles.len(), 2);
    assert!(!styles[0].contains("--fg:#00ff00"));
    assert!(styles[1].contains("--fg:#00ff00"));
    assert!(styles[1].contains("--bg:#ff0000"));
    assert!(!svg.contains(".terminal {"));
}

#[test]
fn assemble_hides_inactive_frames_from_hit_testing() {
    let svg = assemble(&[frame(10.0, 5.0, ""), frame(10.0, 5.0, "")], &[1.0, 1.0]).unwrap();

    assert!(svg.contains(".frame{opacity:0;visibility:hidden;pointer-events:none}"));
    assert!(svg.contains("visibility: visible; pointer-events: auto"));
    assert!(svg.contains("visibility: hidden; pointer-events: none"));
    assert!(svg.contains(".frame:last-of-type{opacity:1;visibility:visible;pointer-events:auto}"));
}

#[test]
fn assemble_rejects_indistinguishable_frame_boundaries() {
    let frames = [frame(10.0, 5.0, "A"), frame(10.0, 5.0, "B")];
    assert!(assemble(&frames, &[f64::MIN_POSITIVE, f64::MAX]).is_err());
}

#[test]
fn still_and_animated_svg_embed_faces_in_their_respective_priority_order() {
    let capture = capture_events(&[(0.0, "\x1b[1mA"), (0.2, "A")]);
    let mut font = test_font();
    font.family = vec!["Primary".into(), "Secondary".into(), "Italic".into()];
    let face = |family: &str, weight| render::FontFace {
        family: family.into(),
        weight,
        style: Some(render::FontStyle::Normal),
        url: format!("{family}.woff2"),
        format: None,
        chars: Rc::new(render::CharSetFn::new(|ch| ch == 'A')),
        unicode_range: None,
        metrics_match: true,
    };
    let mut italic = face("Italic", render::FontWeight::Bold);
    italic.style = Some(render::FontStyle::Italic);
    font.faces = vec![
        face("Secondary", render::FontWeight::Bold),
        face("Primary", render::FontWeight::Normal),
        italic,
    ];
    let options = test_render_options();
    let still = SvgRenderer::from(renderer_options(&options, font.clone()))
        .render_screen(capture.frames[0].screen())
        .unwrap();
    assert!(still.contains("Primary.woff2"));
    assert!(!still.contains("Secondary.woff2"));

    let svg = render(&capture, &options, font.clone()).unwrap();
    assert!(svg.contains("Secondary.woff2"));
    assert!(!svg.contains("Primary.woff2"));

    // Without an exact match, playback relaxes weight before style.
    font.faces.remove(0);
    let relaxed = render(&capture, &options, font).unwrap();
    assert!(relaxed.contains("Primary.woff2"));
    assert!(!relaxed.contains("Italic.woff2"));
}

#[test]
fn still_and_animated_svg_trim_only_fully_embedded_terminal_text() {
    let options = test_render_options();
    let embedded = "data:font/woff2;base64,QUJD";
    let full = "First, Unused, Last, MonoSpace";
    for (text, last_url, covers_space, expected) in [
        ("BA", embedded, false, "First, Last, MonoSpace"),
        ("B", embedded, false, "Last, MonoSpace"),
        (" \x1b[31mA", embedded, false, full),
        (" \x1b[31mB", embedded, true, full),
        (" \x1b[31mA", embedded, true, "First, MonoSpace"),
        ("BA", "last.woff2", false, full),
        ("BA?", embedded, false, full),
    ] {
        let capture = capture_events(&[(0.0, text), (0.2, "\r\x1b[2KA")]);
        let mut font = test_font();
        font.family = vec![
            "First".into(),
            "Unused".into(),
            "Last".into(),
            "MonoSpace".into(),
        ];
        let face = |family: &str, url: &str, letter| render::FontFace {
            family: family.into(),
            weight: render::FontWeight::Normal,
            style: None,
            url: url.into(),
            format: None,
            chars: Rc::new(render::CharSetFn::new(move |ch| {
                ch == letter || (covers_space && letter == 'A' && ch == ' ')
            })),
            unicode_range: None,
            metrics_match: true,
        };
        font.faces = vec![
            face("Last", last_url, 'B'),
            face("Unused", "unused.woff2", 'X'),
            face("First", embedded, 'A'),
        ];
        let still = SvgRenderer::from(renderer_options(&options, font.clone()))
            .render_screen(capture.frames[0].screen())
            .unwrap();
        let animation = render(&capture, &options, font).unwrap();
        let attribute = format!(r#"font-family="{expected}""#);
        assert!(still.contains(&attribute));
        assert!(animation.contains(&attribute));
        assert!(animation.contains(r#"font-family="First, MonoSpace""#));
    }
}

#[test]
fn keep_fallback_when_a_competing_face_lacks_a_glyph() {
    let options = test_render_options();
    let bold = render::FontWeight::Variable(600, 700);
    let normal = render::FontWeight::Normal;
    for (text, weight, style, family, regular, variant) in [
        ("\x1b[1mABA", bold, None, "First", "AB", "A"),
        (
            "\x1b[3mABA",
            normal,
            Some(render::FontStyle::Italic),
            "First",
            "AB",
            "A",
        ),
        ("ABA", normal, None, "First", "AB", "A"),
        ("\x1b[1mABA", bold, None, "FIRST", "B", "A"),
        (" \x1b[1mA\x1b[0mB", bold, None, "First", "B", "A "),
    ] {
        let capture = capture_events(&[(0.0, text), (0.2, "A")]);
        let mut font = test_font();
        font.family = vec!["First".into(), "FIRST".into(), "monospace".into()];
        let face = |family: &str, weight, style, letters: &'static str| render::FontFace {
            family: family.into(),
            weight,
            style,
            url: "data:font/woff2;base64,QUJD".into(),
            format: None,
            chars: Rc::new(render::CharSetFn::new(move |ch| letters.contains(ch))),
            unicode_range: None,
            metrics_match: true,
        };
        font.faces = vec![
            face("First", normal, None, regular),
            face(family, weight, style, variant),
        ];
        let still = SvgRenderer::from(renderer_options(&options, font.clone()))
            .render_screen(capture.frames[0].screen())
            .unwrap();
        let animation = render(&capture, &options, font).unwrap();
        for svg in [still, animation] {
            assert_eq!(svg.matches("@font-face").count(), 2, "{text:?}");
            assert!(
                svg.contains(r#"font-family="First, FIRST, monospace""#),
                "{text:?}"
            );
        }
    }
}

#[test]
fn linked_italic_face_in_a_later_frame_can_override_an_embedded_match() {
    let capture = capture_events(&[(0.0, "\x1b[3mA"), (0.2, "B")]);
    let mut font = test_font();
    font.family = vec!["First".into(), "monospace".into()];
    let linked = render::FontFace {
        family: "First".into(),
        weight: render::FontWeight::Normal,
        style: Some(render::FontStyle::Italic),
        url: "italic.woff2".into(),
        format: None,
        chars: Rc::new(render::CharSetFn::new(|_| true)),
        unicode_range: None,
        metrics_match: true,
    };
    let embedded = render::FontFace {
        style: None,
        url: "data:font/woff2;base64,QUJD".into(),
        chars: Rc::new(render::CharSetFn::new(|ch| ch == 'A')),
        ..linked.clone()
    };
    font.faces = vec![linked, embedded];
    let svg = render(&capture, &test_render_options(), font).unwrap();
    assert_eq!(svg.matches("@font-face").count(), 2);
    assert_eq!(svg.matches(r#"font-family="First, monospace""#).count(), 2);
}

#[test]
fn render_capture_shares_font_faces_without_rewriting_urls() {
    let capture = capture_events(&[(0.0, "A"), (0.2, "B")]);
    for url in [
        "https://example.org/demo.terminal.woff2",
        "data:font/woff2;base64,QUJD",
    ] {
        let mut font = test_font();
        font.faces.push(render::FontFace {
            family: "monospace".into(),
            weight: render::FontWeight::Normal,
            style: None,
            url: url.into(),
            format: None,
            chars: Rc::new(render::CharSetFn::new(|_| true)),
            unicode_range: None,
            metrics_match: true,
        });
        let svg = render(&capture, &test_render_options(), font).unwrap();
        assert_eq!(svg.matches("@font-face").count(), 1);
        assert_eq!(svg.matches(url).count(), 1);
        assert!(svg.find("@font-face").unwrap() < svg.find("<g class=\"frame").unwrap());
        assert_well_formed(&svg);
    }
}

#[test]
fn render_capture_shares_window_artwork_and_unchanged_rows() {
    let capture = capture_events(&[
        (0.0, "unchanged\r\nA"),
        (0.2, "B"),
        (0.4, "\x1b]11;#ff0000\x07C"),
    ]);
    let mut options = test_render_options();
    options.drawing.window.enabled = true;
    options.drawing.window.shadow = true;
    options.window.shadow.enabled = true;

    let result = render(&capture, &options, test_font()).unwrap();
    let document = roxmltree::Document::parse(&result).unwrap();
    let mut ids = HashSet::new();
    for id in document
        .descendants()
        .filter_map(|node| node.attribute("id"))
    {
        assert!(ids.insert(id), "duplicate ID {id}");
    }
    let definitions = document
        .root_element()
        .children()
        .find(|node| node.has_tag_name("defs"))
        .unwrap();
    let backdrops: Vec<_> = document
        .root_element()
        .children()
        .filter(|node| node.has_tag_name("g"))
        .map(|frame| {
            frame
                .descendants()
                .find(|node| node.has_tag_name("use"))
                .unwrap()
                .attribute("href")
                .unwrap()
        })
        .collect();
    assert_eq!(backdrops.len(), 3);
    assert_eq!(backdrops[0], backdrops[1]);
    assert_ne!(backdrops[0], backdrops[2]);
    let red_backdrop = definitions
        .children()
        .find(|node| node.attribute("id") == backdrops[2].strip_prefix('#'))
        .unwrap();
    assert!(
        red_backdrop
            .descendants()
            .any(|node| { node.has_tag_name("rect") && node.attribute("fill") == Some("#ff0000") })
    );
    let rows: Vec<_> = definitions
        .children()
        .filter(|node| {
            node.descendants()
                .filter(|child| child.is_text())
                .filter_map(|child| child.text())
                .map(str::trim)
                .collect::<String>()
                == "unchanged"
        })
        .collect();
    assert_eq!(rows.len(), 1, "{result}");
    let row_href = format!("#{}", rows[0].attribute("id").unwrap());
    assert_eq!(
        document
            .descendants()
            .filter(|node| node.attribute("href") == Some(&row_href))
            .count(),
        3
    );
    for attribute in ["clip-path", "filter", "mask", "href"] {
        for value in document
            .descendants()
            .filter_map(|node| node.attribute(attribute))
        {
            let id = value
                .strip_prefix("url(#")
                .and_then(|value| value.strip_suffix(')'))
                .or_else(|| value.strip_prefix('#'))
                .unwrap();
            assert!(ids.contains(id), "missing referenced ID {id}");
        }
    }
    // One window shadow for each background, however many frames use it.
    assert_eq!(
        document
            .descendants()
            .filter(|node| node.has_tag_name("filter"))
            .filter(|node| node
                .attribute("id")
                .is_some_and(|id| id.ends_with("-shadow")))
            .count(),
        2
    );
    assert!(result.contains(".frame:last-of-type{opacity:1;visibility:visible"));
}

#[test]
fn crossfade_window_without_a_divider_paints_only_the_border_above_the_terminal() {
    let capture = capture_events(&[(0.0, "A"), (0.2, "B")]);
    let mut options = test_render_options();
    options.drawing.window.enabled = true;
    options.crossfade = 0.1;
    options.window.header.border = None;

    let svg = render(&capture, &options, test_font()).unwrap();
    let document = roxmltree::Document::parse(&svg).unwrap();
    let overlay = window_overlay(&document);
    let children = overlay
        .children()
        .filter(|node| node.is_element())
        .map(|node| node.tag_name().name())
        .collect::<Vec<_>>();
    assert_eq!(children, ["rect", "rect"], "{svg}");
}

/// Returns the group painted above the terminal area of a crossfading window.
fn window_overlay<'a>(document: &'a roxmltree::Document<'a>) -> roxmltree::Node<'a, 'a> {
    let interior = document
        .descendants()
        .find(|node| {
            node.attribute("clip-path")
                .is_some_and(|clip| clip == "url(#anim-window-interior)")
        })
        .unwrap();
    let overlay = interior.next_sibling_element().unwrap();
    assert!(overlay.has_tag_name("use"));
    let overlay_id = overlay
        .attribute("href")
        .unwrap()
        .strip_prefix('#')
        .unwrap();
    document
        .descendants()
        .find(|node| node.attribute("id") == Some(overlay_id))
        .unwrap()
}

#[test]
fn crossfade_paints_the_window_divider_above_the_terminal() {
    let capture = capture_events(&[(0.0, "A"), (0.2, "B")]);
    let mut options = test_render_options();
    options.drawing.window.enabled = true;
    options.crossfade = 0.1;
    // Existing styles omit inset and center the stroke on the terminal boundary.
    options.window.header.border = Some(toml::from_str("width = 4\ncolor = '#000000'").unwrap());

    let svg = render(&capture, &options, test_font()).unwrap();
    let document = roxmltree::Document::parse(&svg).unwrap();
    let interior = document
        .descendants()
        .find(|node| {
            node.attribute("clip-path")
                .is_some_and(|clip| clip == "url(#anim-window-interior)")
        })
        .unwrap();
    let divider = window_overlay(&document)
        .children()
        .find(|node| node.has_tag_name("line"))
        .unwrap();
    assert_eq!(divider.attribute("stroke-width"), Some("4"));
    let background = interior.first_element_child().unwrap();
    assert_eq!(background.attribute("y"), divider.attribute("y1"));
}

#[test]
fn crossfade_clips_changing_transparent_backgrounds_inside_one_window() {
    let capture = capture_events(&[(0.0, "\x1b]11;#123456\x07A"), (0.2, "\x1b]11;#ff0000\x07B")]);
    let mut options = test_render_options();
    options.crossfade = 0.1;
    options.drawing.background_opacity = 0.5.into();
    options.drawing.window.enabled = true;
    options.drawing.window.shadow = true;
    options.window.shadow.enabled = true;

    let svg = render(&capture, &options, test_font()).unwrap();
    let document = roxmltree::Document::parse(&svg).unwrap();
    let resolve = |id: &str| {
        document
            .descendants()
            .find(|node| node.attribute("id") == Some(id))
            .unwrap()
    };
    let clip_id = |reference: &str| {
        reference
            .strip_prefix("url(#")
            .unwrap()
            .strip_suffix(')')
            .unwrap()
            .to_owned()
    };
    let root = document.root_element();
    let mut windows = root.children().filter(|node| node.has_tag_name("g"));
    let window = windows.next().unwrap();
    assert!(windows.next().is_none());
    assert!(
        window
            .attribute("transform")
            .unwrap()
            .starts_with("translate(")
    );
    let backdrop_ref = window.first_element_child().unwrap();
    let backdrop = resolve(
        backdrop_ref
            .attribute("href")
            .unwrap()
            .strip_prefix('#')
            .unwrap(),
    );
    let interior = backdrop_ref.next_sibling_element().unwrap();
    let clip = resolve(&clip_id(interior.attribute("clip-path").unwrap()));
    let body = clip.first_element_child().unwrap();
    assert!(body.attribute("rx").is_some());

    let shadow = backdrop
        .children()
        .find(|node| node.attribute("filter").is_some())
        .unwrap();
    assert!(resolve(&clip_id(shadow.attribute("filter").unwrap())).has_tag_name("filter"));
    assert!(resolve(&clip_id(shadow.attribute("mask").unwrap())).has_tag_name("mask"));
    let header_bg = shadow.next_sibling_element().unwrap();
    assert_eq!(header_bg.attribute("fill"), Some("#123456"));
    assert_eq!(header_bg.attribute("fill-opacity"), Some("0.5"));
    let header = resolve(&clip_id(header_bg.attribute("clip-path").unwrap()))
        .first_element_child()
        .unwrap();
    assert_eq!(body.attribute("width"), header.attribute("width"));

    let frames = interior.first_element_child().unwrap();
    let backgrounds: Vec<_> = frames
        .children()
        .filter(|node| node.has_tag_name("g"))
        .map(|frame| {
            let background = frame.first_element_child().unwrap();
            let terminal = background.next_sibling_element().unwrap();
            assert!(terminal.has_tag_name("svg"));
            assert_eq!(background.attribute("y"), header.attribute("height"));
            assert_eq!(terminal.attribute("y"), background.attribute("y"));
            let pixels = |node: roxmltree::Node<'_, '_>, attribute| {
                node.attribute(attribute).unwrap().parse::<f32>().unwrap()
            };
            assert!(
                (pixels(body, "height") - pixels(terminal, "y") - pixels(terminal, "height")).abs()
                    < 0.001
            );
            assert_eq!(background.attribute("fill-opacity"), Some("0.5"));
            background.attribute("fill").unwrap()
        })
        .collect();
    assert_eq!(backgrounds.len(), 2);
    assert_eq!(backgrounds[0], "#123456");
    assert_eq!(backgrounds[1], "#ff0000");
    assert_eq!(
        window_overlay(&document)
            .last_element_child()
            .unwrap()
            .attribute("fill"),
        Some("none")
    );
}

#[test]
fn render_rejects_missing_and_extra_durations() {
    let capture = capture_events(&[(0.0, "a"), (1.0, "b")]);
    assert_eq!(capture.frames.len(), 2);
    let options = render::Options {
        settings: Default::default(),
        font: test_font(),
        theme: Rc::new(test_theme()),
        window: WindowStyleConfig::default().window,
        mode: Mode::Dark,
        title: None,
        background: None,
        foreground: None,
    };
    for durations in [vec![1.0], vec![1.0, 1.0, 1.0]] {
        let timing = Timing {
            durations,
            crossfade: 0.0,
        };
        let error = super::render(&capture, &timing, &options).unwrap_err();
        assert_eq!(error.to_string(), "frame and duration counts must match");
    }
}

#[test]
fn render_capture_shares_profitable_paths_across_frames() {
    let capture = capture_events(&[(0.0, "┼┐┼┐┼┐┼┐┼┐┼┐┼┐┼┐\r\nA"), (1.0, "B"), (2.0, "C")]);
    let result = render(&capture, &test_render_options(), test_font()).unwrap();
    let document = roxmltree::Document::parse(&result).unwrap();
    let root = document.root_element();
    let definitions = root
        .children()
        .find(|node| node.has_tag_name("defs"))
        .unwrap();
    let path = definitions
        .children()
        .find(|node| node.has_tag_name("path"))
        .unwrap();
    let href = format!("#{}", path.attribute("id").unwrap());
    let frames: Vec<_> = root
        .children()
        .filter(|node| node.has_tag_name("g"))
        .collect();
    assert_eq!(frames.len(), 3);
    for frame in frames {
        assert_eq!(
            frame
                .descendants()
                .filter(|node| node.has_tag_name("use") && node.attribute("href") == Some(&href))
                .count(),
            1
        );
    }
}
