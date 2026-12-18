use super::*;

fn f(values: &[Number]) -> Vec<f32> {
    values.iter().map(|&v| f32::from(v)).collect()
}

#[derive(Debug, Deserialize)]
struct Wrapper {
    overlay: Selective<Layers<BlurredEllipse>>,
}

fn parse(text: &str) -> Result<Wrapper, toml::de::Error> {
    toml::from_str::<Wrapper>(text)
}

#[test]
fn test_selective_uniform_and_adaptive() {
    #[derive(Deserialize)]
    struct Colors {
        uniform: SelectiveColor,
        adaptive: SelectiveColor,
    }
    let colors: Colors = toml::from_str(
        r##"
        uniform = "#123456"
        adaptive = { dark = "#000000", light = "#ffffff" }
        "##,
    )
    .unwrap();
    for mode in [Mode::Dark, Mode::Light] {
        assert_eq!(
            colors.uniform.resolve(mode).to_css_hex().to_string(),
            "#123456"
        );
    }
    let hex = |mode| colors.adaptive.resolve(mode).to_css_hex().to_string();
    assert_eq!(hex(Mode::Dark), "#000000");
    assert_eq!(hex(Mode::Light), "#ffffff");
}

#[test]
fn test_overlay_one_or_many_with_defaults() {
    let one = parse(r##"overlay = { ellipse = { rx = 2, ry = 3 }, color = "#ffffff" }"##).unwrap();
    let layers = &one.overlay.resolve(Mode::Dark).0;
    assert_eq!(layers.len(), 1);
    let ellipse = &layers[0];
    // Centered on the shape, filled and not blurred.
    let geometry = &ellipse.ellipse;
    assert_eq!(
        f(&[geometry.cx, geometry.cy, geometry.rx, geometry.ry]),
        [0.0, 0.0, 2.0, 3.0]
    );
    assert!(ellipse.width.is_none());
    assert_eq!(f32::from(ellipse.blur), 0.0);

    let many = parse(
        r##"
        [overlay]
        dark = [
            { ellipse = { cx = -1, cy = 2.5, rx = 9, ry = 9 }, width = 1, blur = 0.25, color = "#ffffff" },
            { ellipse = { rx = 1, ry = 1 }, color = "#000000" },
        ]
        light = []
        "##,
    )
    .unwrap();
    let dark = &many.overlay.resolve(Mode::Dark).0;
    assert_eq!(dark.len(), 2);
    let geometry = &dark[0].ellipse;
    assert_eq!(f(&[geometry.cx, geometry.cy]), [-1.0, 2.5]);
    assert_eq!(dark[0].width.map(f32::from), Some(1.0));
    assert_eq!(f32::from(dark[0].blur), 0.25);
    assert!(many.overlay.resolve(Mode::Light).0.is_empty());
}

#[test]
fn test_overlay_ellipse_requires_positive_radii() {
    for ellipse in [
        "rx = 0, ry = 1",
        "rx = 1, ry = 0",
        "rx = -0.2, ry = 1",
        "rx = 1",
    ] {
        let toml = format!(r##"overlay = {{ ellipse = {{ {ellipse} }}, color = "#ffffff" }}"##);
        let result = parse(&toml);
        assert!(result.is_err(), "{ellipse}: {result:?}");
    }
}

#[test]
fn test_overlay_rejects_unknown_fields() {
    for overlay in [
        r##"{ ellipse = { rx = 1, ry = 1, r = 1 }, color = "#ffffff" }"##,
        r##"{ ellipse = { rx = 1, ry = 1 }, color = "#ffffff", stops = [] }"##,
    ] {
        let result = parse(&format!("overlay = {overlay}"));
        assert!(result.is_err(), "{overlay}: {result:?}");
    }
}
