use super::*;
use crate::render::{FontMetrics, FontOptions, FontWeights};
use svgkit::node::element::Element;

fn render(node: &dyn Node) -> anyhow::Result<Pixmap> {
    render_at_scale(node, 1)
}

fn render_at_scale(node: &dyn Node, scale: u32) -> anyhow::Result<Pixmap> {
    let mut pixels = Pixmap::new(48 * scale, 48 * scale).unwrap();
    draw(
        &mut pixels,
        node,
        node,
        (48.0, 48.0),
        scale as f32,
        Fonts::new(
            &FontOptions {
                family: vec![],
                size: 12.0,
                metrics: FontMetrics {
                    width: 0.6,
                    ascender: 0.8,
                    descender: -0.2,
                },
                faces: vec![],
                weights: FontWeights::default(),
            },
            Vec::new(),
        )?,
        &[],
    )?;
    Ok(pixels)
}

fn node(name: &str, attrs: &[(&str, &str)]) -> Element {
    let mut element = Element::new(name);
    for &(key, value) in attrs {
        element.assign(key, value);
    }
    element
}

#[test]
fn masks_and_viewports_clip_transformed_shapes() {
    let mut root = Element::new("svg");
    let mut mask = node("mask", &[("id", "half")]);
    mask.append(node(
        "rect",
        &[("width", "12"), ("height", "40"), ("fill", "white")],
    ));
    root.append(mask);
    let mut clip = node("clipPath", &[("id", "empty")]);
    clip.append(node("rect", &[("width", "NaN"), ("height", "24")]));
    root.append(clip);
    root.append(node(
        "rect",
        &[
            ("width", "22"),
            ("height", "22"),
            ("clip-path", "url(#empty)"),
        ],
    ));
    let mut viewport = node(
        "svg",
        &[
            ("width", "24"),
            ("height", "24"),
            ("viewBox", "0 0 24 24"),
            ("overflow", "hidden"),
        ],
    );
    viewport.append(node(
        "rect",
        &[
            ("width", "40"),
            ("height", "40"),
            ("fill", "red"),
            ("mask", "url(#half)"),
        ],
    ));
    root.append(viewport);
    root.append(node("svg", &[("width", "0")]));
    root.append(node("rect", &[("width", "NaN")]));
    let pixels = render(&root).unwrap();
    assert_eq!(pixels.pixel(4, 4).unwrap().red(), 255);
    assert_eq!(pixels.pixel(15, 4).unwrap().alpha(), 0);
    assert_eq!(pixels.pixel(4, 25).unwrap().alpha(), 0);
}

#[test]
fn invalid_artwork_reports_the_unsupported_attribute_or_element() {
    let mut definitions = node("defs", &[]);
    definitions.append(node("style", &[]));
    for (node, message) in [
        (
            node("rect", &[("fill", "invalid")]),
            "invalid still artwork color",
        ),
        (node("use", &[]), "unsupported still artwork element"),
        (node("style", &[]), "unsupported still artwork element"),
        (definitions, "unsupported still artwork element"),
        (
            node(
                "rect",
                &[("width", "4"), ("height", "4"), ("mask", "url(#absent)")],
            ),
            "missing artwork definition",
        ),
        (
            node(
                "rect",
                &[("width", "4"), ("height", "4"), ("mask", "invalid")],
            ),
            "invalid artwork reference",
        ),
    ] {
        assert!(render(&node).unwrap_err().to_string().contains(message));
    }
}

#[test]
fn empty_clips_and_offscreen_effects_leave_no_pixels() {
    let mut root = Element::new("svg");
    let mut clip = node("clipPath", &[("id", "clip")]);
    clip.append(node(
        "rect",
        &[("x", "90"), ("width", "5"), ("height", "5")],
    ));
    root.append(clip);
    root.append(node(
        "rect",
        &[("width", "8"), ("height", "8"), ("clip-path", "url(#clip)")],
    ));
    let mut filter = node("filter", &[("id", "blur")]);
    filter.append(node("feGaussianBlur", &[("stdDeviation", "2")]));
    root.append(filter);
    root.append(node(
        "rect",
        &[
            ("x", "90"),
            ("width", "8"),
            ("height", "8"),
            ("filter", "url(#blur)"),
        ],
    ));
    assert!(
        render(&root)
            .unwrap()
            .pixels()
            .iter()
            .all(|pixel| pixel.alpha() == 0)
    );
}

#[test]
fn text_and_stroke_style_overrides_are_inherited() {
    for (weight, expected) in [("bold", 700), ("normal", 400), ("525", 525)] {
        let element = node("text", &[("font-weight", weight), ("font-style", "italic")]);
        let style = Style::default().inherit(&element).unwrap();
        assert_eq!(style.weight, expected);
        assert!(style.italic);
    }
    for (cap, expected) in [
        ("round", LineCap::Round),
        ("square", LineCap::Square),
        ("butt", LineCap::Butt),
    ] {
        let element = node("line", &[("stroke-linecap", cap)]);
        assert_eq!(
            Style::default().inherit(&element).unwrap().line_cap,
            expected
        );
    }
}

#[test]
fn group_opacity_applies_to_the_composited_children() {
    let mut group = node("g", &[("opacity", "0.5")]);
    group.append(node("rect", &[("width", "20"), ("height", "20")]));
    group.append(node(
        "rect",
        &[("x", "10"), ("width", "20"), ("height", "20")],
    ));
    let pixels = render(&group).unwrap();

    assert_eq!(pixels.pixel(5, 5).unwrap().alpha(), 128);
    assert_eq!(pixels.pixel(15, 5), pixels.pixel(5, 5));
}

#[test]
fn blur_inside_a_clip_includes_source_pixels_outside_it() {
    let mut root = Element::new("svg");
    let mut clip = node("clipPath", &[("id", "clip")]);
    clip.append(node(
        "rect",
        &[("x", "20"), ("width", "20"), ("height", "30")],
    ));
    root.append(clip);
    let mut filter = node("filter", &[("id", "blur")]);
    filter.append(node("feGaussianBlur", &[("stdDeviation", "3")]));
    root.append(filter);
    let mut group = node("g", &[("clip-path", "url(#clip)")]);
    group.append(node(
        "rect",
        &[
            ("x", "12"),
            ("width", "7"),
            ("height", "24"),
            ("filter", "url(#blur)"),
        ],
    ));
    root.append(group);
    let pixels = render(&root).unwrap();

    assert_eq!(pixels.pixel(19, 12).unwrap().alpha(), 0);
    assert!(pixels.pixel(21, 12).unwrap().alpha() > 0);
}

#[test]
fn a_filter_cannot_allocate_an_unbounded_source_halo() {
    let mut root = Element::new("svg");
    let mut filter = node("filter", &[("id", "blur")]);
    filter.append(node("feGaussianBlur", &[("stdDeviation", "1000000")]));
    root.append(filter);
    root.append(node(
        "rect",
        &[("width", "10"), ("height", "10"), ("filter", "url(#blur)")],
    ));
    assert!(
        render(&root)
            .unwrap_err()
            .to_string()
            .contains("filter layer is too large")
    );
}

#[test]
fn unsupported_group_effects_report_an_error() {
    let group = node("g", &[("filter", "url(#blur)")]);
    assert!(
        render(&group)
            .unwrap_err()
            .to_string()
            .contains("unsupported PNG filter or mask on g")
    );
}

#[test]
fn relative_font_weights_use_the_inherited_weight() {
    for (inherited, lighter, bolder) in [
        (80, 80, 400),
        (300, 100, 400),
        (400, 100, 700),
        (550, 400, 900),
        (700, 400, 900),
        (750, 700, 900),
        (950, 700, 950),
    ] {
        let style = Style {
            weight: inherited,
            ..Style::default()
        };
        for (keyword, expected) in [("lighter", lighter), ("bolder", bolder)] {
            let mut text = Element::new("text");
            text.assign("font-weight", keyword);
            assert_eq!(style.inherit(&text).unwrap().weight, expected);
        }
    }
}

#[test]
fn shape_opacity_applies_after_fill_and_stroke() {
    let mut shape = node(
        "rect",
        &[
            ("x", "6"),
            ("y", "6"),
            ("width", "20"),
            ("height", "20"),
            ("stroke", "black"),
            ("stroke-width", "4"),
            ("fill-opacity", "0.5"),
            ("stroke-opacity", "0.5"),
        ],
    );
    let opaque = render(&shape).unwrap();
    shape.assign("opacity", "0.5");
    let faded = render(&shape).unwrap();

    for (x, original, expected) in [(5, 128, 64), (7, 192, 96), (10, 128, 64)] {
        assert_eq!(opaque.pixel(x, 12).unwrap().alpha(), original);
        assert_eq!(faded.pixel(x, 12).unwrap().alpha(), expected);
    }
}

#[test]
fn windowless_background_covers_fractional_bitmap_edges() {
    let mut root = node("svg", &[("width", "23.2"), ("height", "17.3")]);
    root.append(node("rect", &[("width", "100%"), ("height", "100%")]));
    let options = FontOptions {
        family: vec![],
        size: 12.0,
        metrics: FontMetrics {
            width: 0.6,
            ascender: 0.8,
            descender: -0.2,
        },
        faces: vec![],
        weights: FontWeights::default(),
    };
    let mut pixels = Pixmap::new(47, 35).unwrap();
    draw(
        &mut pixels,
        &root,
        &root,
        (23.2, 17.3),
        2.0,
        Fonts::new(&options, vec![]).unwrap(),
        &[],
    )
    .unwrap();
    assert!(pixels.pixels().iter().all(|pixel| pixel.alpha() == 255));
}

#[test]
fn blur_spread_scales_with_the_artwork() {
    let mut root = Element::new("svg");
    let mut filter = node("filter", &[("id", "blur")]);
    filter.append(node("feGaussianBlur", &[("stdDeviation", "3")]));
    root.append(filter);
    root.append(node(
        "rect",
        &[
            ("x", "20"),
            ("y", "12"),
            ("width", "16"),
            ("height", "24"),
            ("filter", "url(#blur)"),
        ],
    ));
    let normal = render_at_scale(&root, 1).unwrap();
    let doubled = render_at_scale(&root, 2).unwrap();
    let normal_alpha = normal.pixel(17, 24).unwrap().alpha();
    let doubled_alpha = doubled.pixel(34, 48).unwrap().alpha();
    assert!(normal_alpha > 20 && normal_alpha.abs_diff(doubled_alpha) <= 16);
}

#[test]
fn shared_radial_paint_tracks_ellipse_bounds_and_opacity() {
    let mut root = node("g", &[]);
    let mut gradient = node("radialGradient", &[("id", "reflection")]);
    gradient.append(node("stop", &[("offset", "0%"), ("stop-color", "red")]));
    gradient.append(node(
        "stop",
        &[
            ("offset", "100%"),
            ("stop-color", "red"),
            ("stop-opacity", "0.2"),
        ],
    ));
    root.append(gradient);
    root.append(node(
        "ellipse",
        &[
            ("cx", "20.5"),
            ("cy", "12.5"),
            ("rx", "16"),
            ("ry", "8"),
            ("fill", "url(#reflection)"),
            ("fill-opacity", "0.5"),
        ],
    ));
    root.append(node(
        "ellipse",
        &[
            ("cx", "20.5"),
            ("cy", "32.5"),
            ("rx", "8"),
            ("ry", "6"),
            ("fill", "none"),
            ("stroke", "url(#reflection)"),
            ("stroke-width", "4"),
        ],
    ));
    let image = render(&root).unwrap();
    let alpha = |x, y| image.pixel(x, y).unwrap().alpha();
    assert!(alpha(20, 12).abs_diff(128) <= 2);
    assert!(alpha(28, 12).abs_diff(77) <= 2);
    assert!(alpha(20, 16).abs_diff(77) <= 2);
    assert_eq!(alpha(20, 32), 0);
    assert!(alpha(27, 32).abs_diff(77) <= 3);
    assert!(alpha(28, 32).abs_diff(51) <= 3);
}

#[test]
fn unsupported_paint_references_report_errors() {
    let text = node("text", &[("fill", "url(#reflection)")]);
    assert!(
        Style::default()
            .inherit(&text)
            .unwrap()
            .text_paint()
            .is_err()
    );
    let mut root = node("g", &[]);
    root.append(node("mask", &[("id", "mask")]));
    root.append(node("circle", &[("r", "5"), ("fill", "url(#mask)")]));
    assert!(
        render(&root)
            .unwrap_err()
            .to_string()
            .contains("unsupported artwork paint server")
    );
}
