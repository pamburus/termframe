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
fn test_global_config() {
    // Initialize with custom settings
    let mut settings = Settings::default();
    settings.terminal.width.current = 100.into();
    settings.terminal.height.current = 40.into();

    crate::config::global::initialize(settings.clone());

    // Get should return our custom settings
    let global_settings = crate::config::global::get();
    assert_eq!(global_settings.terminal.width.current, 100.into());
    assert_eq!(global_settings.terminal.height.current, 40.into());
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
fn theme_schema_checks_hex_colors_and_palette_indices() {
    use serde_json::json;

    let schema = serde_json::from_str(include_str!("../../schema/json/theme.schema.json")).unwrap();
    let validator = jsonschema::draft7::new(&schema).unwrap();
    let mut theme = json!({
        "tags": ["dark"],
        "theme": {"colors": {
            "background": "#112233",
            "foreground": "#ffffff",
            "palette": {"0": "#000000", "255": "#ffffff"}
        }}
    });
    assert!(validator.is_valid(&theme));
    assert!(serde_json::from_value::<ThemeConfig>(theme.clone()).is_ok());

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
