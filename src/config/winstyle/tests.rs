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
fn adaptive_button_values_report_unknown_keys() {
    for (field, value) in [
        ("overlay", "[]"),
        ("fill", "'#123456'"),
        ("stroke", "'#abcdef'"),
    ] {
        let input =
            format!("offset = 0\n{field} = {{ dark = {value}, light = {value}, ligt = {value} }}");
        let error = toml::from_str::<WindowButton>(&input).unwrap_err();
        assert!(
            error.message().contains("unknown field `ligt`"),
            "{field}: {error}"
        );
    }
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

#[test]
fn overlay_schema_and_loader_agree_on_ellipse_radii() {
    use serde_json::json;

    let schema = schemars::schema_for!(BlurredEllipse);
    let schema = serde_json::to_value(schema).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let mut overlay = json!({"ellipse": {"rx": 0.5, "ry": 1}, "color": "#aabbccdd"});
    assert!(validator.is_valid(&overlay));
    assert!(serde_json::from_value::<BlurredEllipse>(overlay.clone()).is_ok());

    for radius in [0.0, -0.5] {
        overlay["ellipse"]["rx"] = json!(radius);
        assert!(!validator.is_valid(&overlay));
        assert!(serde_json::from_value::<BlurredEllipse>(overlay.clone()).is_err());
    }

    overlay["ellipse"]["rx"] = json!(0.5);
    overlay["color"] = json!("red");
    assert!(validator.is_valid(&overlay));
    assert!(serde_json::from_value::<BlurredEllipse>(overlay.clone()).is_ok());

    overlay["color"] = json!("not-a-color");
    assert!(!validator.is_valid(&overlay));
    assert!(serde_json::from_value::<BlurredEllipse>(overlay).is_err());
}

#[test]
fn overlay_schema_checks_stroke_width_and_blur() {
    let schema = serde_json::to_value(schemars::schema_for!(BlurredEllipse)).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let mut overlay = serde_json::json!({
        "ellipse": {"rx": 1, "ry": 1}, "color": "#aabbcc", "width": 1, "blur": 0
    });
    assert!(validator.is_valid(&overlay));
    overlay["width"] = serde_json::json!(0);
    assert!(!validator.is_valid(&overlay));
    overlay["width"] = serde_json::json!(1);
    overlay["blur"] = serde_json::json!(-0.1);
    assert!(!validator.is_valid(&overlay));
}

#[test]
fn window_border_schema_rejects_unknown_settings() {
    let schema = serde_json::to_value(schemars::schema_for!(WindowBorder)).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let mut border = serde_json::json!({
        "colors": {"inner": "#123456", "outer": "#abcdef"}, "width": 1, "radius": 2
    });
    assert!(validator.is_valid(&border));
    border["gapp"] = serde_json::json!(1);
    assert!(!validator.is_valid(&border));
}

#[test]
fn radial_opacity_requires_pairs_of_percentages() {
    use serde_json::json;

    let schema = serde_json::to_value(schemars::schema_for!(BlurredEllipse)).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    for (stops, valid) in [
        (json!([[0, 100], [100, 0]]), true),
        (json!([[101, 0]]), false),
        (json!([[0, 101]]), false),
        (json!([[50]]), false),
    ] {
        let overlay = json!({
            "ellipse": {"rx": 1, "ry": 1}, "color": "#ffffff", "radial-opacity": stops
        });
        assert_eq!(validator.is_valid(&overlay), valid, "{overlay}");
        assert_eq!(
            serde_json::from_value::<BlurredEllipse>(overlay).is_ok(),
            valid
        );
    }
}

#[test]
fn button_overlay_offsets_may_repeat_but_must_not_decrease() {
    use serde_json::json;

    let valid = json!({
        "ellipse": {"rx": 1, "ry": 1}, "color": "#ffffff",
        "radial-opacity": [[0, 0], [80, 100], [80, 0]]
    });
    let mut invalid = valid.clone();
    invalid["radial-opacity"] = json!([[80, 100], [20, 0], [10, 0]]);
    let button =
        |overlay| serde_json::from_value::<WindowButton>(json!({"offset": 0, "overlay": overlay}));
    assert!(button(json!(null)).unwrap().overlay.is_none());
    assert!(button(valid.clone()).is_ok());
    for (overlay, location) in [
        (invalid.clone(), "overlay layer 1"),
        (
            json!({"light": [valid, invalid], "dark": valid}),
            "overlay.light layer 2",
        ),
        (
            json!({"light": valid, "dark": invalid}),
            "overlay.dark layer 1",
        ),
    ] {
        let error = button(overlay).unwrap_err().to_string();
        assert!(error.contains(location), "{error}");
        assert!(
            error.contains("radial-opacity pair 2 decreases from 80% to 20%"),
            "{error}"
        );
    }
}

#[test]
fn toml_overlay_reports_a_late_decrease() {
    let error = toml::from_str::<WindowButton>(
        r##"
        offset = 10
        [overlay]
        ellipse = { rx = 8, ry = 9 }
        color = "#abcdef"
        radial-opacity = [[0, 100], [80, 100], [20, 0]]
        "##,
    )
    .unwrap_err();
    assert!(
        error
            .message()
            .contains("overlay layer 1 radial-opacity pair 3 decreases from 80% to 20%")
    );
}

#[test]
fn button_overlay_checks_width_and_blur() {
    let parse_button = |settings: &str| {
        toml::from_str::<WindowButton>(&format!(
            r##"
            offset = 0
            [overlay]
            light = []
            dark = [
                {{ ellipse = {{ rx = 1, ry = 1 }}, color = "#ffffff" }},
                {{ ellipse = {{ rx = 1, ry = 1 }}, color = "#ffffff", {settings} }},
            ]
            "##
        ))
    };
    parse_button("width = 0.25, blur = 0").unwrap();
    for settings in ["width = inf", "width = nan", "blur = nan", "blur = inf"] {
        assert!(parse_button(settings).is_err(), "{settings}");
    }
    for (field, value) in [("width", "0"), ("width", "-1"), ("blur", "-0.1")] {
        let error = parse_button(&format!("{field} = {value}")).unwrap_err();
        let message = error.message();
        assert!(
            message.contains(&format!("overlay.dark layer 2 {field}")),
            "{message}"
        );
        assert!(
            message.to_lowercase().contains(&format!("got {value}")),
            "{message}"
        );
    }
}

#[test]
fn window_schema_and_loader_agree_on_color_forms() {
    let schema = serde_json::to_value(schemars::schema_for!(WindowBorderColors)).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    for (color, valid) in [
        ("#AbC", true),
        ("#abcd", true),
        ("#abcdef", true),
        ("#12345678", true),
        ("ABC", true),
        ("ABCDEF1", false),
        ("ABCDEFa", false),
        (" RebeccaPurple ", true),
        ("\u{85}red", true),
        ("\u{feff}red", false),
        ("transparent", true),
        ("RGB(255, 0, 0)", true),
        ("hsl(120 50% 50% / 25%)", true),
        ("rgb(from rgb(1 2 3) r g b)", true),
        ("#12", false),
        ("#12345", false),
        ("#1234567", false),
        ("1234567", false),
        ("#123456789", false),
        ("#xyz", false),
        ("unknown", false),
        ("unknown(1 2 3)", false),
    ] {
        let colors =
            serde_json::json!({"inner": color, "outer": {"dark": color, "light": "#ffffff"}});
        assert_eq!(
            serde_json::from_value::<WindowBorderColors>(colors.clone()).is_ok(),
            valid,
            "{color}"
        );
        assert_eq!(validator.is_valid(&colors), valid, "{color}");
    }
}

#[test]
fn window_color_schema_offers_named_formats_and_loadable_completions() {
    use std::collections::BTreeSet;

    use crate::config::schema::CssColor;

    let schema = serde_json::to_value(schemars::schema_for!(CssColor)).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let formats = schema["anyOf"].as_array().unwrap();
    let mut expected = BTreeSet::from([
        "CssHexColor",
        "NamedColor",
        "NonCanonicalColorName",
        "RgbColor",
        "HslColor",
        "HwbColor",
        "HsvColor",
        "LabColor",
        "LchColor",
        "OklabColor",
        "OklchColor",
        "ColorFunction",
    ]);
    for format in formats {
        let reference = format["$ref"].as_str().unwrap();
        let name = reference.rsplit('/').next().unwrap();
        assert!(
            expected.remove(name),
            "Unexpected or duplicate format: {name}"
        );
        let definition = schema
            .pointer(reference.strip_prefix('#').unwrap())
            .unwrap();
        let variant = jsonschema::validator_for(definition).unwrap();
        let values = if name == "NamedColor" {
            let names = definition["enum"].as_array().unwrap();
            assert_eq!(names.len(), csscolorparser::NAMED_COLORS.len() + 1);
            assert!(names.iter().any(|name| name == "transparent"));
            names
        } else {
            definition["examples"].as_array().unwrap()
        };
        assert!(!values.is_empty());
        for value in values {
            assert!(validator.is_valid(value), "{reference}: {value}");
            assert!(variant.is_valid(value), "{reference}: {value}");
            assert!(
                serde_json::from_value::<Color>(value.clone()).is_ok(),
                "{reference}: {value}"
            );
        }
    }
    assert!(expected.is_empty(), "Missing formats: {expected:?}");
}

#[test]
fn window_style_rejects_non_finite_numbers() {
    let style = include_str!("../../../assets/window-styles/macos.toml");
    let input = style.replace("blur = 12", "blur = nan");
    let error = toml::from_str::<WindowStyleConfig>(&input).unwrap_err();
    assert!(error.to_string().contains("blur = nan"), "{error}");
    assert!(error.message().contains("finite"), "{error}");

    for (original, replacement) in [
        ("offset = 16", "offset = -inf"),
        ("gap = 0.25", "gap = 1e100"),
        ("left = 32", "left = nan"),
        ("cy = 4", "cy = nan"),
        ("cy = 4", "cx = inf"),
        ("rx = 11", "rx = -inf"),
        ("ry = 7.5", "ry = nan"),
    ] {
        let input = style.replacen(original, replacement, 1);
        assert!(
            toml::from_str::<WindowStyleConfig>(&input).is_err(),
            "{replacement}"
        );
    }
}

#[test]
fn button_overlay_preserves_layer_errors() {
    let valid = "{ ellipse = { rx = 2, ry = 1 }, color = 'red' }";
    let invalid = valid.replace("rx = 2", "rx = 0");
    for (value, location, cause) in [
        (
            invalid.clone(),
            "overlay layer 1",
            "radii of an ellipse must be positive",
        ),
        (
            format!("{{ light = [], dark = [{valid}, {invalid}] }}"),
            "overlay.dark layer 2",
            "radii of an ellipse must be positive",
        ),
        (
            "{ dark = [], light = { ellipse = { rx = 1 } } }".to_owned(),
            "overlay.light layer 1",
            "missing field `ry`",
        ),
    ] {
        let error =
            toml::from_str::<WindowButton>(&format!("offset = 0\noverlay = {value}")).unwrap_err();
        assert!(
            error.message().contains(location) && error.message().contains(cause),
            "{error}"
        );
    }
}
