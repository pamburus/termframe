use super::{FileFormat, Source, animation, theme::ThemeConfig};
use crate::config::{FontFamilyOption, FontWeight, Number, PaddingOption, Settings, ThemeSetting};

#[test]
fn test_default_settings() {
    // Test that default settings can be loaded
    let settings = Settings::default();
    assert_eq!(settings.terminal.width.min(), 80.into());
    assert_eq!(settings.terminal.height.min(), 24.into());
}

#[test]
fn test_padding_option_resolve() {
    // Test uniform padding
    let uniform = PaddingOption::Uniform(Number::from(5.0));
    let padding = uniform.resolve();
    assert_eq!(padding.top, Number::from(5.0));
    assert_eq!(padding.bottom, Number::from(5.0));
    assert_eq!(padding.left, Number::from(5.0));
    assert_eq!(padding.right, Number::from(5.0));

    // Test symmetric padding
    let symmetric = PaddingOption::Symmetric {
        vertical: Number::from(2.0),
        horizontal: Number::from(3.0),
    };
    let padding = symmetric.resolve();
    assert_eq!(padding.top, Number::from(2.0));
    assert_eq!(padding.bottom, Number::from(2.0));
    assert_eq!(padding.left, Number::from(3.0));
    assert_eq!(padding.right, Number::from(3.0));

    // Test asymmetric padding
    let asymmetric = PaddingOption::Asymmetric(crate::config::Padding {
        top: Number::from(1.0),
        bottom: Number::from(2.0),
        left: Number::from(3.0),
        right: Number::from(4.0),
    });
    let padding = asymmetric.resolve();
    assert_eq!(padding.top, Number::from(1.0));
    assert_eq!(padding.bottom, Number::from(2.0));
    assert_eq!(padding.left, Number::from(3.0));
    assert_eq!(padding.right, Number::from(4.0));
}

#[test]
fn test_font_family_option() {
    // Test single font family
    let single = FontFamilyOption::Single("Monospace".to_string());
    assert_eq!(single.primary(), "Monospace");
    assert_eq!(single.resolve(), vec!["Monospace".to_string()]);
    assert!(single.contains("Monospace"));
    assert!(!single.contains("Other"));

    // Test multiple font families
    let multiple = FontFamilyOption::Multiple(vec![
        "Monospace".to_string(),
        "Courier".to_string(),
        "Consolas".to_string(),
    ]);
    assert_eq!(multiple.primary(), "Monospace");
    assert_eq!(
        multiple.resolve(),
        vec![
            "Monospace".to_string(),
            "Courier".to_string(),
            "Consolas".to_string()
        ]
    );
    assert!(multiple.contains("Monospace"));
    assert!(multiple.contains("Courier"));
    assert!(multiple.contains("Consolas"));
    assert!(!multiple.contains("Other"));
}

#[test]
fn test_theme_setting_resolve() {
    // Test fixed theme
    let fixed = ThemeSetting::Fixed("dark".to_string());
    assert_eq!(fixed.resolve(crate::config::mode::Mode::Light), "dark");
    assert_eq!(fixed.resolve(crate::config::mode::Mode::Dark), "dark");

    // Test adaptive theme
    let adaptive = ThemeSetting::Adaptive {
        light: "light-theme".to_string(),
        dark: "dark-theme".to_string(),
    };
    assert_eq!(
        adaptive.resolve(crate::config::mode::Mode::Light),
        "light-theme"
    );
    assert_eq!(
        adaptive.resolve(crate::config::mode::Mode::Dark),
        "dark-theme"
    );
}

#[test]
fn test_theme_setting_normalized() {
    let fixed = ThemeSetting::Fixed("dark".to_string());
    let normalized = fixed.normalized();
    assert!(matches!(normalized, ThemeSetting::Fixed(ref s) if s == "dark"));

    let adaptive = ThemeSetting::Adaptive {
        light: "same".to_string(),
        dark: "same".to_string(),
    };
    let normalized = adaptive.normalized();
    assert!(matches!(normalized, ThemeSetting::Fixed(ref s) if s == "same"));

    let adaptive = ThemeSetting::Adaptive {
        light: "light-theme".to_string(),
        dark: "dark-theme".to_string(),
    };
    let normalized = adaptive.normalized();
    assert!(
        matches!(normalized, ThemeSetting::Adaptive { ref light, ref dark } if light == "light-theme" && dark == "dark-theme")
    );
}

#[test]
fn test_theme_setting_display() {
    let fixed = ThemeSetting::Fixed("my-theme".to_string());
    assert_eq!(fixed.to_string(), "my-theme");

    let adaptive = ThemeSetting::Adaptive {
        light: "light-theme".to_string(),
        dark: "dark-theme".to_string(),
    };
    assert_eq!(adaptive.to_string(), "dark:dark-theme,light:light-theme");
}

#[test]
fn test_theme_setting_from_str() {
    let fixed = ThemeSetting::from("my-theme");
    assert!(matches!(fixed, ThemeSetting::Fixed(ref s) if s == "my-theme"));

    let adaptive = ThemeSetting::from("dark:dark-theme,light:light-theme");
    assert!(
        matches!(adaptive, ThemeSetting::Adaptive { ref light, ref dark } if light == "light-theme" && dark == "dark-theme")
    );

    let adaptive = ThemeSetting::from("light:light-theme,dark:dark-theme");
    assert!(
        matches!(adaptive, ThemeSetting::Adaptive { ref light, ref dark } if light == "light-theme" && dark == "dark-theme")
    );

    let adaptive = ThemeSetting::from("dark:dark-theme,unknown:foo,light:light-theme");
    assert!(
        matches!(adaptive, ThemeSetting::Adaptive { ref light, ref dark } if light == "light-theme" && dark == "dark-theme")
    );
}

#[test]
fn test_font_weight_display() {
    assert_eq!(FontWeight::Normal.to_string(), "normal");
    assert_eq!(FontWeight::Bold.to_string(), "bold");
    assert_eq!(FontWeight::Fixed(400).to_string(), "400");
    assert_eq!(FontWeight::Fixed(700).to_string(), "700");
}

#[test]
fn test_padding_mul() {
    let padding = crate::config::Padding {
        top: Number::from(1.0),
        bottom: Number::from(2.0),
        left: Number::from(3.0),
        right: Number::from(4.0),
    };

    // Test multiplication
    let result = padding * 2.0;
    assert_eq!(result.top, Number::from(2.0));
    assert_eq!(result.bottom, Number::from(4.0));
    assert_eq!(result.left, Number::from(6.0));
    assert_eq!(result.right, Number::from(8.0));

    // Test multiplication assign
    let mut padding = padding;
    padding *= 2.0;
    assert_eq!(padding.top, Number::from(2.0));
    assert_eq!(padding.bottom, Number::from(4.0));
    assert_eq!(padding.left, Number::from(6.0));
    assert_eq!(padding.right, Number::from(8.0));
}

#[test]
fn svg_palette_accepts_modes_and_legacy_booleans() {
    use super::VarPalette::{Inline, Off, Stylesheet};
    use serde_json::json;

    let schema =
        serde_json::from_str(include_str!("../../schema/json/config.schema.json")).unwrap();
    let validator = jsonschema::draft7::new(&schema).unwrap();
    assert_eq!(Settings::default().rendering.svg.var_palette, Off);
    for (value, expected) in [
        (json!(false), Some(Off)),
        (json!(true), Some(Inline)),
        (json!("off"), Some(Off)),
        (json!("inline"), Some(Inline)),
        (json!("stylesheet"), Some(Stylesheet)),
        (json!("unknown"), None),
        (json!(1), None),
    ] {
        let config = json!({"rendering":{"svg":{"var-palette": &value}}});
        assert_eq!(validator.is_valid(&config), expected.is_some(), "{value}");
        let toml = format!("[rendering.svg]\nvar-palette = {value}");
        let settings = Settings::load([Source::string(toml, FileFormat::Toml)]);
        assert_eq!(
            settings.ok().map(|s| s.rendering.svg.var_palette),
            expected,
            "{value}"
        );
    }
}

#[test]
fn settings_schema_and_loader_agree_on_animation_limits() {
    use serde_json::json;

    let schema =
        serde_json::from_str(include_str!("../../schema/json/config.schema.json")).unwrap();
    let validator = jsonschema::draft7::new(&schema).unwrap();
    for (fps, crossfade, valid) in [
        (0.5, 0.0, true),
        (animation::Fps::MAX, 1.0, true),
        (0.0, 0.5, false),
        (animation::Fps::MAX + 1.0, 0.5, false),
        (20.0, -0.1, false),
        (20.0, 1.1, false),
    ] {
        let partial = json!({"animation": {"fps": fps, "crossfade": crossfade}});
        assert_eq!(validator.is_valid(&partial), valid, "{partial}");
        assert_eq!(
            Settings::load([Source::string(partial.to_string(), FileFormat::Json)]).is_ok(),
            valid,
            "{partial}"
        );
    }
}

#[test]
fn settings_schema_accepts_a_one_axis_padding_override() {
    let schema =
        serde_json::from_str(include_str!("../../schema/json/config.schema.json")).unwrap();
    let partial = serde_json::json!({"padding": {"horizontal": 1.2}});
    assert!(jsonschema::draft7::is_valid(&schema, &partial));
    let settings = Settings::load([Source::string(
        "[padding]\nhorizontal = 1.2",
        FileFormat::Toml,
    )])
    .unwrap();
    let padding = settings.padding.resolve();
    assert_eq!(padding.left, Number::from(1.2));
    assert_eq!(padding.top, Settings::default().padding.resolve().top);
}

#[test]
fn theme_schema_checks_css_colors_and_palette_indices() {
    use serde_json::json;

    let schema = serde_json::from_str(include_str!("../../schema/json/theme.schema.json")).unwrap();
    let validator = jsonschema::draft7::new(&schema).unwrap();
    let mut theme = json!({
        "tags": ["dark"],
        "theme": {"colors": {
            "background": "rebeccapurple",
            "foreground": "rgb(255, 255, 255)",
            "bright-foreground": "#abc",
            "palette": {"0": "lime", "255": "hsl(0 100% 50%)"}
        }}
    });
    assert!(validator.is_valid(&theme));
    let parsed = serde_json::from_value::<ThemeConfig>(theme.clone()).unwrap();
    let colors = parsed.theme.resolve(super::mode::Mode::Dark);
    let rendered = crate::theme::Theme::from_config(colors);
    assert_eq!(rendered.bg.to_css_hex().to_string(), "#663399");
    assert_eq!(rendered.fg.to_css_hex().to_string(), "#ffffff");
    assert_eq!(
        rendered.bright_fg.unwrap().to_css_hex().to_string(),
        "#aabbcc"
    );
    assert_eq!(rendered.palette[0].to_css_hex().to_string(), "#00ff00");
    assert_eq!(rendered.palette[255].to_css_hex().to_string(), "#ff0000");

    theme["theme"]["colors"]["bright-forground"] = json!("#ffffff");
    assert!(!validator.is_valid(&theme));
    theme["theme"]["colors"]
        .as_object_mut()
        .unwrap()
        .remove("bright-forground");

    theme["theme"]["colors"]["palette"]["256"] = json!("#ffffff");
    assert!(!validator.is_valid(&theme));
    theme["theme"]["colors"]["palette"]
        .as_object_mut()
        .unwrap()
        .remove("256");

    theme["theme"]["colors"]["background"] = json!("not-a-color");
    assert!(!validator.is_valid(&theme));
    assert!(serde_json::from_value::<ThemeConfig>(theme).is_err());
}

#[test]
fn settings_schema_guides_background_opacity_to_the_display_range() {
    let schema =
        serde_json::from_str(include_str!("../../schema/json/config.schema.json")).unwrap();
    let validator = jsonschema::draft7::new(&schema).unwrap();
    for (opacity, valid) in [(-0.1, false), (0.0, true), (1.0, true), (1.5, false)] {
        let settings = serde_json::json!({"rendering": {"background-opacity": opacity}});
        assert_eq!(validator.is_valid(&settings), valid, "{settings}");
    }
}

#[test]
fn user_directory_override_requires_only_an_absolute_path() {
    use std::path::Path;

    let absolute = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert_eq!(
        super::select_user_dir(Some(absolute.into()), None).as_deref(),
        Some(absolute)
    );
    for path in [None, Some("".into()), Some("relative".into())] {
        assert_eq!(
            super::select_user_dir(path, Some(absolute)).as_deref(),
            Some(absolute)
        );
    }
}

#[test]
fn yaml_theme_colors_require_strings_in_every_position() {
    use super::{
        load::{Format, parse},
        theme::Colors,
    };

    let colors =
        "background: red\nforeground: white\nbright-foreground: blue\npalette: {0: green}\n";
    for (name, path) in [
        ("red", "background"),
        ("white", "foreground"),
        ("blue", "bright-foreground"),
        ("green", "palette.0"),
    ] {
        let quoted = colors.replace(name, "'123'");
        parse::<Colors>(&quoted, Format::Yaml).unwrap();
        let error = parse::<Colors>(&colors.replace(name, "123"), Format::Yaml)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(path) && error.contains("valid css color"),
            "{error}"
        );
    }
}

#[test]
fn selective_forwards_uniform_scalars() {
    use super::{Selective, mode::Mode};
    use serde_json::Value;
    for input in ["true", "null", "-1", "1.5", r#""abc""#] {
        let setting: Selective<Value> = serde_json::from_str(input).unwrap();
        assert_eq!(
            setting.resolve(Mode::Light),
            &serde_json::from_str::<Value>(input).unwrap()
        );
    }
    let borrowed: Selective<&str> = serde_json::from_str(r#""abc""#).unwrap();
    assert_eq!(*borrowed.resolve(Mode::Dark), "abc");
}

#[test]
fn wrapped_yaml_numbers_keep_their_original_type_and_width() {
    use super::{
        Selective,
        load::{Format, parse},
    };
    for input in ["300\n", "{light: 1, dark: 300}\n"] {
        assert!(
            parse::<Selective<u8>>(input, Format::Yaml).is_err(),
            "{input}"
        );
    }
    for input in ["[300]\n", "{light: [], dark: [300]}\n"] {
        assert!(
            parse::<Selective<Vec<u8>>>(input, Format::Yaml).is_err(),
            "{input}"
        );
    }
}

#[test]
fn raw_bytes_are_not_configuration_strings() {
    use serde::{
        Deserialize,
        de::value::{BytesDeserializer, Error},
    };
    let input = BytesDeserializer::<Error>::new(b"red");
    let error = super::Selective::<String>::deserialize(input).unwrap_err();
    assert!(
        error.to_string().contains("expected a configuration value"),
        "{error}"
    );
}

#[test]
fn wrappers_preserve_optional_values_and_newtypes() {
    use super::{Selective, mode::Mode};
    use serde::Deserialize;

    #[derive(Debug, Deserialize, PartialEq)]
    struct Size(u8);

    let uniform: Selective<Option<u8>> = serde_json::from_str("7").unwrap();
    assert_eq!(uniform.resolve(Mode::Dark), &Some(7));
    let layers: Selective<Vec<Option<Size>>> = serde_json::from_str("[7,null]").unwrap();
    assert_eq!(layers.resolve(Mode::Dark).as_slice(), [Some(Size(7)), None]);
    let one: Selective<Size> = serde_json::from_str("7").unwrap();
    assert_eq!(one.resolve(Mode::Dark), &Size(7));
    let adaptive: Selective<Option<Size>> =
        serde_json::from_str(r#"{"light":7,"dark":null}"#).unwrap();
    assert_eq!(adaptive.resolve(Mode::Light), &Some(Size(7)));
    assert_eq!(adaptive.resolve(Mode::Dark), &None);
}

#[test]
fn wrappers_preserve_enum_inputs() {
    use super::{Selective, mode::Mode};
    #[derive(Debug, serde::Deserialize, PartialEq)]
    enum Kind {
        Solid,
        Width(u8),
    }
    let items: Selective<Vec<Kind>> = serde_json::from_str(r#"["Solid",{"Width":2}]"#).unwrap();
    assert_eq!(
        items.resolve(Mode::Dark).as_slice(),
        [Kind::Solid, Kind::Width(2)]
    );
}

#[test]
fn wrappers_preserve_newtypes_around_null() {
    use super::{Selective, mode::Mode};
    #[derive(serde::Deserialize, Debug, PartialEq)]
    struct Maybe(Option<u8>);
    let uniform: Selective<Maybe> = serde_json::from_str("null").unwrap();
    assert_eq!(uniform.resolve(Mode::Light), &Maybe(None));
    let list: Selective<Vec<Maybe>> = serde_json::from_str("[null,7]").unwrap();
    assert_eq!(
        list.resolve(Mode::Dark).as_slice(),
        [Maybe(None), Maybe(Some(7))]
    );
}

#[test]
fn wrappers_reject_trailing_enum_entries() {
    use super::{
        Selective,
        load::{Format, parse},
    };
    #[derive(serde::Deserialize, Debug, PartialEq)]
    enum Kind {
        Width(u8),
    }
    for key in ["dark", "other"] {
        let input = format!("[{{Width: 3, {key}: 2}}]\n");
        assert!(parse::<Selective<Vec<Kind>>>(&input, Format::Yaml).is_err());
    }
}

#[test]
fn wrappers_preserve_nested_yaml_numbers() {
    use super::{
        Selective,
        load::{Format, parse},
    };
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Row {
        sizes: Vec<u8>,
    }
    let valid = parse::<Selective<Vec<Row>>>("[{sizes: [44]}]\n", Format::Yaml).unwrap();
    assert_eq!(valid.resolve(super::mode::Mode::Dark)[0].sizes, [44]);
    for n in [300, -256] {
        for input in [
            format!("{{sizes: [{n}]}}\n"),
            format!("[{{sizes: [{n}]}}]\n"),
        ] {
            assert!(parse::<Selective<Vec<Row>>>(&input, Format::Yaml).is_err());
        }
    }
}

#[test]
fn wrapped_fixed_arrays_require_exact_length() {
    use super::{
        Selective,
        load::{Format, parse},
    };
    #[derive(serde::Deserialize)]
    struct Config {
        rows: Selective<Vec<Row>>,
        pair: Selective<[u8; 2]>,
    }
    #[derive(serde::Deserialize)]
    struct Row {
        pair: [u8; 2],
    }
    for (format, inputs) in [
        (
            Format::Yaml,
            [
                "rows: [{pair: [1,2]}]\npair: [3,4]\n",
                "rows: [{pair: [1,2,3]}]\npair: [3,4]\n",
                "rows: [{pair: [1,2]}]\npair: [3,4,5]\n",
            ],
        ),
        (
            Format::Toml,
            [
                "rows=[{pair=[1,2]}]\npair=[3,4]",
                "rows=[{pair=[1,2,3]}]\npair=[3,4]",
                "rows=[{pair=[1,2]}]\npair=[3,4,5]",
            ],
        ),
    ] {
        let value = parse::<Config>(inputs[0], format).unwrap();
        assert_eq!(value.rows.resolve(super::mode::Mode::Dark)[0].pair, [1, 2]);
        assert!(matches!(value.pair, Selective::Uniform([3, 4])));
        for input in &inputs[1..] {
            assert!(parse::<Config>(input, format).is_err(), "{input}");
        }
    }
}

#[test]
fn wrapped_yaml_map_keys_keep_their_width() {
    use super::{
        Selective,
        load::{Format, parse},
    };
    type Maps = Selective<Vec<std::collections::HashMap<u8, u8>>>;
    let maps = parse::<Maps>("[{44: 1}]\n", Format::Yaml).unwrap();
    assert_eq!(maps.resolve(super::mode::Mode::Dark)[0][&44], 1);
    assert!(parse::<Maps>("[{300: 1}]\n", Format::Yaml).is_err());
}

#[test]
fn optional_mode_values_still_require_both_keys() {
    type Setting = super::Selective<Option<u8>>;
    let schema = serde_json::to_value(schemars::schema_for!(Setting)).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    for (input, valid) in [
        (r#"{"light":7}"#, false),
        (r#"{"dark":null}"#, false),
        (r#"{}"#, false),
        (r#"{"light":7,"dark":null}"#, true),
        (r#"{"light":null,"dark":7}"#, true),
        ("null", true),
    ] {
        assert_eq!(
            serde_json::from_str::<Setting>(input).is_ok(),
            valid,
            "{input}"
        );
        assert_eq!(
            validator.is_valid(&serde_json::from_str(input).unwrap()),
            valid,
            "{input}"
        );
    }
}

#[test]
fn css_colors_compose_without_field_adapters() {
    use super::{
        CssColor,
        load::{Format, parse},
    };
    use std::collections::HashMap;

    #[derive(serde::Deserialize, schemars::JsonSchema)]
    struct Swatches {
        colors: HashMap<String, Vec<Option<CssColor>>>,
        accent: Option<CssColor>,
    }

    let sample = "colors: {brand: [red, null, '#123']}\n";
    let swatches = parse::<Swatches>(sample, Format::Yaml).unwrap();
    assert!(swatches.accent.is_none());
    let colors = &swatches.colors["brand"];
    assert_eq!(colors[0].unwrap().to_css_hex().to_string(), "#ff0000");
    assert!(colors[1].is_none());
    assert_eq!(colors[2].unwrap().to_css_hex().to_string(), "#112233");
    assert!(parse::<Swatches>(&sample.replace("'#123'", "123"), Format::Yaml).is_err());
    let schema = serde_json::to_value(schemars::schema_for!(Swatches)).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&serde_json::json!({"colors":{"brand":["red",null,"#123"]}})));
    assert!(!validator.is_valid(&serde_json::json!({"colors":{"brand":[123]}})));
}

#[test]
fn theme_tags_accept_lists_and_comma_separated_names() {
    use super::theme::{Tag, Tags};
    for input in [r#"["dark","light"]"#, r#""dark, light""#] {
        let tags: Tags = serde_json::from_str(input).unwrap();
        assert!(tags.contains(Tag::Dark) && tags.contains(Tag::Light));
    }
}

#[test]
fn percentages_validate_yaml_before_narrowing() {
    use super::{
        load::{Format, parse},
        types::Percentage,
    };
    for input in ["-256", "101", "300", "0.5", "'50'"] {
        assert!(
            parse::<Percentage>(&format!("{input}\n"), Format::Yaml).is_err(),
            "{input}"
        );
    }
    assert_eq!(
        parse::<Percentage>("100\n", Format::Yaml).unwrap().get(),
        100
    );
}

#[test]
fn window_style_percentages_keep_checked_construction() {
    use super::winstyle::Percentage;
    assert_eq!(Percentage::try_from(100u8).unwrap().get(), 100);
    assert_eq!(
        Percentage::try_from(101u8).unwrap_err(),
        "percentage exceeds 100"
    );
}

#[test]
fn ordered_lists_compare_only_the_selected_component() {
    use super::{
        ByIndex, Ordered,
        load::{Format, parse},
    };
    type Pairs = Ordered<[i16; 2], ByIndex<1>>;
    let values = parse::<Pairs>("[[5,-2],[3,-2],[1,0]]", Format::Json).unwrap();
    assert_eq!(&*values, &[[5, -2], [3, -2], [1, 0]]);
    let error = parse::<Pairs>("[[1,3],[2,1]]", Format::Json)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("[1][1]") && error.contains("key decreases"),
        "{error}"
    );
    let error = parse::<Ordered<i16>>("[2,1]", Format::Json)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("[1]") && error.contains("value decreases"),
        "{error}"
    );
    assert!(parse::<Ordered<i16>>("false", Format::Json).is_err());
    assert!(parse::<Pairs>("[1]", Format::Json).is_err());
}

#[test]
fn ordering_requires_comparable_keys() {
    use super::{Ordered, types::Bounded};
    #[derive(serde::Deserialize)]
    struct Samples {
        values: Ordered<f64>,
    }
    for values in ["[nan]", "[1.0, nan]"] {
        assert!(toml::from_str::<Samples>(&format!("values = {values}")).is_err());
    }
    let samples: Samples = toml::from_str("values = [1.0, 1.0]").unwrap();
    assert_eq!(&*samples.values, &[1.0, 1.0]);
    let ticks = serde_json::from_str::<Ordered<super::types::PositiveNumber>>("[1,1.0,2]").unwrap();
    assert_eq!(ticks[0], ticks[1]);
    let error = serde_json::from_str::<Ordered<Bounded<u8, 1, 10>>>("[4,2]").unwrap_err();
    assert!(error.to_string().contains("value decreases from 4 to 2"));
}

mod composition;

#[test]
fn css_color_supports_mutable_access_without_exposing_its_storage() {
    let mut color: super::CssColor = serde_json::from_str(r#""red""#).unwrap();
    color.a = 0.5;
    assert_eq!(color.to_rgba8(), [255, 0, 0, 128]);
}
