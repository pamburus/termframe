use super::load::{Format, parse as load_value};
use super::*;
use crate::config::mode::Mode;

fn f(values: &[Number]) -> Vec<f32> {
    values.iter().map(|&v| f32::from(v)).collect()
}

#[derive(Debug, Deserialize)]
struct Wrapper {
    overlay: Selective<Vec<EllipseOverlay>>,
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
fn test_overlay_arrays_with_defaults() {
    let one =
        parse(r##"overlay = [{ ellipse = { rx = 2, ry = 3 }, color = "#ffffff" }]"##).unwrap();
    let layers = one.overlay.resolve(Mode::Dark);
    assert_eq!(layers.len(), 1);
    let ellipse = &layers[0];
    // Centered on the shape, filled and not blurred.
    let geometry = &ellipse.ellipse;
    assert_eq!(
        f(&[geometry.cx, geometry.cy, *geometry.rx, *geometry.ry]),
        [0.0, 0.0, 2.0, 3.0]
    );
    assert!(ellipse.width.is_none());
    assert_eq!(ellipse.blur.f32(), 0.0);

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
    let dark = many.overlay.resolve(Mode::Dark);
    assert_eq!(dark.len(), 2);
    let geometry = &dark[0].ellipse;
    assert_eq!(f(&[geometry.cx, geometry.cy]), [-1.0, 2.5]);
    assert_eq!(dark[0].width.map(|width| width.f32()), Some(1.0));
    assert_eq!(dark[0].blur.f32(), 0.25);
    assert!(many.overlay.resolve(Mode::Light).is_empty());
}

#[test]
fn test_overlay_ellipse_requires_positive_radii() {
    for ellipse in [
        "rx = 0, ry = 1",
        "rx = 1, ry = 0",
        "rx = -0.2, ry = 1",
        "rx = 1",
    ] {
        let toml = format!(r##"overlay = [{{ ellipse = {{ {ellipse} }}, color = "#ffffff" }}]"##);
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
        let result = parse(&format!("overlay = [{overlay}]"));
        assert!(result.is_err(), "{overlay}: {result:?}");
    }
}

#[test]
fn overlay_schema_and_loader_agree_on_ellipse_radii() {
    use serde_json::json;

    let schema = schemars::schema_for!(EllipseOverlay);
    let schema = serde_json::to_value(schema).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let mut overlay = json!({"ellipse": {"rx": 0.5, "ry": 1}, "color": "#aabbccdd"});
    assert!(validator.is_valid(&overlay));
    assert!(serde_json::from_value::<EllipseOverlay>(overlay.clone()).is_ok());

    for radius in [0.0, -0.5] {
        overlay["ellipse"]["rx"] = json!(radius);
        assert!(!validator.is_valid(&overlay));
        assert!(serde_json::from_value::<EllipseOverlay>(overlay.clone()).is_err());
    }

    overlay["ellipse"]["rx"] = json!(0.5);
    overlay["color"] = json!("red");
    assert!(validator.is_valid(&overlay));
    assert!(serde_json::from_value::<EllipseOverlay>(overlay.clone()).is_ok());

    overlay["color"] = json!("not-a-color");
    assert!(!validator.is_valid(&overlay));
    assert!(serde_json::from_value::<EllipseOverlay>(overlay).is_err());
}

#[test]
fn overlay_schema_checks_stroke_width_and_blur() {
    let schema = serde_json::to_value(schemars::schema_for!(EllipseOverlay)).unwrap();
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

    let schema = serde_json::to_value(schemars::schema_for!(EllipseOverlay)).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    for (stops, valid) in [
        (json!([[0, 100], [100, 0]]), true),
        (json!([[101, 0]]), false),
        (json!([[0, 101]]), false),
        (json!([[50]]), false),
        (json!([[]]), false),
        (json!([[0, 1, 2]]), false),
    ] {
        let overlay = json!({
            "ellipse": {"rx": 1, "ry": 1}, "color": "#ffffff", "radial-opacity": stops
        });
        assert_eq!(validator.is_valid(&overlay), valid, "{overlay}");
        assert_eq!(
            serde_json::from_value::<EllipseOverlay>(overlay).is_ok(),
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
    let button = |overlay| {
        load_value::<WindowButton>(
            &json!({"offset": 0, "overlay": overlay}).to_string(),
            Format::Json,
        )
    };
    assert!(button(json!(null)).unwrap().overlay.is_none());
    assert!(button(json!([valid])).is_ok());
    for (overlay, location) in [
        (json!([invalid]), "overlay[0]"),
        (
            json!({"light": [valid, invalid], "dark": [valid]}),
            "overlay.light[1]",
        ),
        (
            json!({"light": [valid], "dark": [invalid]}),
            "overlay.dark[0]",
        ),
    ] {
        let error = button(overlay).unwrap_err().to_string();
        assert!(
            error.contains(&format!("{location}.radial-opacity[1][0]")),
            "{error}"
        );
        assert!(
            error.contains("offset decreases from 80% to 20%"),
            "{error}"
        );
    }
}

#[test]
fn toml_overlay_reports_a_late_decrease() {
    let input = r##"offset = 10
[[overlay]]
ellipse = { rx = 8, ry = 9 }
color = "#abcdef"
radial-opacity = [
    [0, 100], [80, 100],
    [20, 0],
]
"##;
    let error = load_value::<WindowButton>(input, Format::Toml)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("overlay[0].radial-opacity[2][0]")
            && error.contains("line 7, column 6")
            && error.contains("offset decreases from 80% to 20%"),
        "{error}"
    );
}

#[test]
fn button_overlay_checks_width_and_blur() {
    let parse_button = |settings: &str| {
        load_value::<WindowButton>(
            &format!(
                r##"
            offset = 0
            [overlay]
            light = []
            dark = [
                {{ ellipse = {{ rx = 1, ry = 1 }}, color = "#ffffff" }},
                {{ ellipse = {{ rx = 1, ry = 1 }}, color = "#ffffff", {settings} }},
            ]
            "##
            ),
            Format::Toml,
        )
    };
    parse_button("width = 0.25, blur = 0").unwrap();
    for settings in ["width = inf", "width = nan", "blur = nan", "blur = inf"] {
        assert!(parse_button(settings).is_err(), "{settings}");
    }
    for (field, value) in [("width", "0"), ("width", "-1"), ("blur", "-0.1")] {
        let error = parse_button(&format!("{field} = {value}")).unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains(&format!("overlay.dark[1].{field}")),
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
                serde_json::from_value::<CssColor>(value.clone()).is_ok(),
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
        (format!("[{invalid}]"), "overlay[0]", "must be positive"),
        (
            format!("{{ light = [], dark = [{valid}, {invalid}] }}"),
            "overlay.dark[1]",
            "must be positive",
        ),
        (
            "{ dark = [], light = [{ ellipse = { rx = 1 } }] }".to_owned(),
            "overlay.light[0]",
            "missing field `ry`",
        ),
    ] {
        let error =
            load_value::<WindowButton>(&format!("offset = 0\noverlay = {value}"), Format::Toml)
                .unwrap_err();
        assert!(
            error.to_string().contains(location) && error.to_string().contains(cause),
            "{error}"
        );
    }
}

#[test]
fn toml_loader_keeps_value_spans_and_paths() {
    let input = "offset = 0\n[overlay]\nlight = []\ndark = [\n    { ellipse = { rx = 2, ry = 1 }, color = \"red\" },\n    { ellipse = { rx = 0, ry = 1 }, color = \"red\" },\n]\n";
    for value in ["0", "'oops'", "-2", "inf", "nan"] {
        let s = input.replace("rx = 0", &format!("rx = {value}"));
        let error = load_value::<WindowButton>(&s, Format::Toml)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("overlay.dark[1].ellipse.rx") && error.contains("line 6, column 24"),
            "{error}"
        );
        assert!(!error.contains("untagged"), "{error}");
    }
    let s =
        include_str!("../../../assets/window-styles/macos.toml").replacen("rx = 15,", "rx = 0,", 1);
    let error = WindowStyleConfig::from_buf(s.as_bytes(), Format::Toml)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("window.buttons.items[0].overlay.dark[1].ellipse.rx"),
        "{error}"
    );
    let s = "offset=0\n'é'=1\noverlay=[{color='ré',ellipse={rx=1,ry=1}}]";
    let error = load_value::<WindowButton>(s, Format::Toml)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("overlay[0].color") && error.contains("line 3, column 17"),
        "{error}"
    );
}

#[test]
fn loader_reports_adaptive_fill_and_rejects_mixed_maps() {
    for (format, input) in [
        (
            Format::Toml,
            "offset=0\nfill={light='red',dark='bad-color'}",
        ),
        (
            Format::Json,
            r#"{"offset":0,"fill":{"light":"red","dark":"bad-color"}}"#,
        ),
        (
            Format::Yaml,
            "offset: 0\nfill:\n  light: red\n  dark: bad-color\n",
        ),
    ] {
        let native = match format {
            Format::Toml => toml::from_str::<WindowButton>(input)
                .unwrap_err()
                .to_string(),
            Format::Json => serde_json::from_str::<WindowButton>(input)
                .unwrap_err()
                .to_string(),
            // The loader can add a position even when the color parser
            // supplied only the cause.
            Format::Yaml => {
                yaml_peg::serde::from_str::<WindowButton>(input)
                    .unwrap_err()
                    .msg
            }
        };
        let error = load_value::<WindowButton>(input, format).unwrap_err();
        assert!(
            matches!(&error,load::ParseError::Setting{path,..} if path=="fill.dark"),
            "{error}"
        );
        assert!(
            error.to_string().contains(&native) && !native.contains("untagged"),
            "{error} vs {native}"
        );
    }
    for value in [
        "{light=[]}",
        "{dark=[],light=[],color='red'}",
        "{ellipse={rx=1,ry=1},color='red',dark=[]}",
        "42",
        "'bad-layer'",
        "['oops']",
    ] {
        let error = load_value::<WindowButton>(&format!("offset=0\noverlay={value}"), Format::Toml)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("overlay") && !error.contains("untagged"),
            "{error}"
        );
    }
    let syntax = "offset = [";
    assert_eq!(
        load_value::<WindowButton>(syntax, Format::Toml)
            .unwrap_err()
            .to_string(),
        toml::from_str::<WindowButton>(syntax)
            .unwrap_err()
            .to_string()
    );
    assert!(load_value::<WindowButton>("offset=0\nfuture=true", Format::Toml).is_ok());
}

#[test]
fn selective_accepts_scalar_inputs() {
    let number = serde_json::from_str::<Selective<u8>>("7").unwrap();
    assert_eq!(*number.resolve(Mode::Light), 7);
}

#[test]
fn color_maps_report_unknown_keys_in_any_order() {
    for field in ["fill", "stroke"] {
        for entries in [
            r#""ligt":"red","light":"red","dark":"blue""#,
            r#""light":"red","dark":"blue","ligt":"red""#,
        ] {
            let input = format!(r#"{{"offset":0,"{field}":{{{entries}}}}}"#);
            let error = load_value::<WindowButton>(&input, Format::Json).unwrap_err();
            assert!(
                error.to_string().contains("unknown field `ligt`"),
                "{error}"
            );
        }
    }
}

#[test]
fn gradient_types_are_diagnosed_at_the_correct_level() {
    for (stops, cause) in [
        ("42", "a list of gradient stops"),
        ("[42]", "an offset and opacity pair"),
        ("[[true, 1]]", "an integer percentage"),
        ("[[0,101]]", "percentage exceeds 100"),
    ] {
        let input = format!(
            "offset=0\n[[overlay]]\nellipse={{rx=1,ry=1}}\ncolor='red'\nradial-opacity={stops}"
        );
        let error = load_value::<WindowButton>(&input, Format::Toml)
            .unwrap_err()
            .to_string();
        assert!(error.contains(cause), "{error}");
    }
}

#[test]
fn gradient_percentages_keep_scalar_positions() {
    for (pair, column) in [("[101, 0]", 20), ("[0, 101]", 23), ("[-1, 0]", 20)] {
        let input = format!(
            "offset=0\n[[overlay]]\nellipse={{rx=1,ry=1}}\ncolor='red'\nradial-opacity = [{pair}]"
        );
        let error = load_value::<WindowButton>(&input, Format::Toml)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(&format!("line 5, column {column}")),
            "{error}"
        );
    }
}

#[test]
fn yaml_button_colors_require_strings() {
    load_value::<WindowButton>("offset: 0\nfill: '123'\n", Format::Yaml).unwrap();
    for (setting, path) in [
        ("fill: {light: red, dark: 123}", "fill.dark"),
        ("stroke: {light: 123, dark: blue}", "stroke.light"),
        (
            "overlay: {dark: [], light: [{ellipse: {rx: 1, ry: 1}, color: 123}]}",
            "overlay.light[0].color",
        ),
        (
            "overlay: [{ellipse: {rx: 1, ry: 1}, color: 123}]",
            "overlay[0].color",
        ),
    ] {
        let input = format!("offset: 0\n{setting}\n");
        load_value::<WindowButton>(&input.replace("123", "'123'"), Format::Yaml).unwrap();
        let error = load_value::<WindowButton>(&input, Format::Yaml).unwrap_err();
        assert!(error.to_string().contains(path), "{error}");
    }
}

#[test]
fn yaml_gradient_percentages_reject_wrapping_integers() {
    let parse = |pair: &str| {
        load_value::<WindowButton>(
            &format!(
                "offset: 0\noverlay:\n- ellipse: {{rx: 1, ry: 1}}\n  color: red\n  radial-opacity: [{pair}]\n"
            ),
            Format::Yaml,
        )
    };
    parse("[0, 100], [100, 0]").unwrap();
    for invalid in [300, -256] {
        for (index, pair) in [format!("[{invalid}, 0]"), format!("[0, {invalid}]")]
            .iter()
            .enumerate()
        {
            let error = parse(pair).unwrap_err().to_string();
            assert!(
                error.contains(&format!("overlay[0].radial-opacity[0][{index}]")),
                "{error}"
            );
        }
    }
}

#[test]
fn window_border_colors_keep_the_mode_and_native_location() {
    let input = "inner = 'red'\nouter = { light = 'white', dark = 123 }";
    let error = load_value::<WindowBorderColors>(input, Format::Toml)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("outer.dark")
            && error.contains("valid css color")
            && error.contains("line 2, column 35"),
        "{error}"
    );
    let yaml = "inner: '123'\nouter: {light: white, dark: 123}\n";
    let error = load_value::<WindowBorderColors>(yaml, Format::Yaml)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("outer.dark") && error.contains("valid css color"),
        "{error}"
    );
}

#[test]
fn overlay_requires_arrays_in_both_forms() {
    use serde_json::json;
    let schema = serde_json::to_value(schemars::schema_for!(WindowButton)).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let layer = json!({"ellipse":{"rx":2,"ry":3},"color":"red","blur":1});
    for (overlay, valid) in [
        (json!([layer]), true),
        (json!({"light":[layer],"dark":[]}), true),
        (layer.clone(), false),
        (json!({"light":layer,"dark":[]}), false),
        (json!({"light":[],"dark":layer}), false),
        (json!({"light":[],"dark":[],"ellipse":{}}), false),
    ] {
        let input = json!({"offset":0,"overlay":overlay});
        assert_eq!(validator.is_valid(&input), valid, "{input}");
        assert_eq!(
            load_value::<WindowButton>(&input.to_string(), Format::Json).is_ok(),
            valid,
            "{input}"
        );
    }
}
