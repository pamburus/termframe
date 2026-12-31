use std::str::FromStr;

use crate::cli::FontWeight;
use crate::config::{self, FontFamilyOption, PaddingOption, Patch, Settings, ThemeSetting};

#[test]
fn test_font_weight_from_str() {
    // Test parsing "normal"
    let weight = FontWeight::from_str("normal").unwrap();
    assert!(matches!(weight, FontWeight::Normal));

    // Test parsing "bold"
    let weight = FontWeight::from_str("bold").unwrap();
    assert!(matches!(weight, FontWeight::Bold));

    // Test parsing numeric weight
    let weight = FontWeight::from_str("400").unwrap();
    assert!(matches!(weight, FontWeight::Fixed(400)));

    // Test parsing invalid weight
    let result = FontWeight::from_str("invalid");
    assert!(result.is_err());
}

#[test]
fn test_font_weight_conversion() {
    // Test conversion from config::FontWeight to cli::FontWeight
    let config_normal = config::FontWeight::Normal;
    let cli_normal: FontWeight = config_normal.into();
    assert!(matches!(cli_normal, FontWeight::Normal));

    let config_bold = config::FontWeight::Bold;
    let cli_bold: FontWeight = config_bold.into();
    assert!(matches!(cli_bold, FontWeight::Bold));

    let config_fixed = config::FontWeight::Fixed(500);
    let cli_fixed: FontWeight = config_fixed.into();
    assert!(matches!(cli_fixed, FontWeight::Fixed(500)));

    // Test conversion from cli::FontWeight to config::FontWeight
    let cli_normal = FontWeight::Normal;
    let config_normal: config::FontWeight = cli_normal.into();
    assert!(matches!(config_normal, config::FontWeight::Normal));

    let cli_bold = FontWeight::Bold;
    let config_bold: config::FontWeight = cli_bold.into();
    assert!(matches!(config_bold, config::FontWeight::Bold));

    let cli_fixed = FontWeight::Fixed(600);
    let config_fixed: config::FontWeight = cli_fixed.into();
    assert!(matches!(config_fixed, config::FontWeight::Fixed(600)));
}

#[test]
fn test_opt_patch() {
    // Create base settings
    let mut settings = Settings::default();
    settings.terminal.width.current = 80.into();
    settings.terminal.height.current = 24.into();
    settings.font.family = FontFamilyOption::Single("Default".to_string());
    settings.theme = ThemeSetting::Fixed("default".to_string());
    settings.window.enabled = false;

    // Create test options with overrides
    let opt = create_test_opt();

    // Apply patch
    let patched = opt.patch(settings);

    // Verify patched settings
    assert_eq!(patched.terminal.width.current, 100.into());
    assert_eq!(patched.terminal.height.current, 50.into());
    assert!(matches!(patched.font.family, FontFamilyOption::Multiple(_)));
    if let FontFamilyOption::Multiple(families) = &patched.font.family {
        assert_eq!(families.len(), 2);
        assert_eq!(families[0], "Monospace");
        assert_eq!(families[1], "Consolas");
    }
    assert!(matches!(patched.theme, ThemeSetting::Fixed(_)));
    if let ThemeSetting::Fixed(theme) = &patched.theme {
        assert_eq!(theme, "dark");
    }
    assert!(patched.window.enabled);

    // Check padding
    if let PaddingOption::Uniform(padding) = patched.padding {
        assert_eq!(padding, 8.0.into());
    } else {
        panic!("Expected uniform padding");
    }
}

// Create a test-specific utility function to create a patching Opt
fn create_test_opt() -> impl Patch {
    struct TestOpt {
        pub width: u16,
        pub height: u16,
        pub font_family: Vec<String>,
        pub theme: Option<String>,
        pub window: bool,
        pub padding: Option<f32>,
    }

    impl Patch for TestOpt {
        fn patch(&self, settings: Settings) -> Settings {
            let mut settings = settings;

            settings.terminal.width.current = self.width.into();
            settings.terminal.height.current = self.height.into();
            if !self.font_family.is_empty() {
                settings.font.family = FontFamilyOption::Multiple(self.font_family.clone());
            }
            if let Some(theme) = &self.theme {
                settings.theme = ThemeSetting::Fixed(theme.clone());
            }
            settings.window.enabled = self.window;
            if let Some(padding) = self.padding {
                settings.padding = PaddingOption::Uniform(padding.into());
            }

            settings
        }
    }

    TestOpt {
        width: 100,
        height: 50,
        font_family: vec!["Monospace".to_string(), "Consolas".to_string()],
        theme: Some("dark".to_string()),
        window: true,
        padding: Some(8.0),
    }
}

#[test]
fn invocation_defaults_are_independent() {
    use clap::{CommandFactory, Parser};

    use crate::cli::Opt;

    let cases = [(90, "first-theme", 15), (120, "second-theme", 19)];
    for order in [cases, [cases[1], cases[0]]] {
        for (width, theme, size) in order {
            let input = format!(
                "theme = '{theme}'\n[terminal]\nwidth = {width}\n[font]\nsize = {size}\n[syntax]\ntheme = '{theme}'"
            );
            let settings =
                Settings::load([config::Source::string(input, ::config::FileFormat::Toml)])
                    .unwrap();
            let help = Opt::command_with_settings(&settings)
                .render_help()
                .to_string();
            assert!(help.contains(&format!("[default: {width}]")));
            assert!(help.contains(&format!("[default: {size}]")));
            let opt = Opt::try_parse_with_settings(&settings, ["termframe"]).unwrap();
            assert_eq!(opt.width.current, width.into());
            assert_eq!(opt.font_size, size as f32);
            assert_eq!(opt.theme.to_string(), theme);
            assert_eq!(opt.syntax_theme.as_ref().unwrap().to_string(), theme);
            assert_eq!(help.matches(&format!("[default: {theme}]")).count(), 2);
            assert_eq!(opt.patch(settings).font.size, (size as f32).into());
        }
    }

    Opt::try_parse_from(["termframe"]).unwrap();
    let settings = Settings::load([config::Source::string(
        "[terminal]\nwidth = 137\n[window]\nenabled = true",
        ::config::FileFormat::Toml,
    )])
    .unwrap();
    let mut opt = Opt::try_parse_with_settings(&settings, ["termframe"]).unwrap();
    opt.try_update_from(["termframe", "--font-size", "25"])
        .unwrap();
    assert_eq!(opt.width.current, 137.into());
    assert!(opt.window);
    assert_eq!(opt.font_size, 25.0);
    assert_eq!(opt.patch(settings.clone()).font.size, 25.0.into());
    opt.try_update_from(["termframe", "--window=false"])
        .unwrap();
    assert!(!opt.window);
    Opt::command().debug_assert();
}

#[test]
fn partial_updates_preserve_omitted_options_with_defaults() {
    use clap::Parser;

    use crate::cli::Opt;

    assert_eq!(Opt::try_parse_from(["termframe"]).unwrap().timeout, 5);
    let mut command =
        Opt::try_parse_from(["termframe", "--timeout", "8", "--timeout", "10"]).unwrap();
    assert_eq!(command.timeout, 10);
    command
        .try_update_from(["termframe", "--font-size", "25"])
        .unwrap();
    assert_eq!(command.timeout, 10);
    command
        .try_update_from(["termframe", "--timeout", "20"])
        .unwrap();
    assert_eq!(command.timeout, 20);

    let mut animation =
        Opt::try_parse_from(["termframe", "--record", "--start-at", "2.5"]).unwrap();
    animation
        .try_update_from(["termframe", "--font-size", "25"])
        .unwrap();
    assert_eq!(animation.start_at, 2.5);
    assert!(animation.record);

    let mut options = Opt::try_parse_from(["termframe"]).unwrap();
    options.try_update_from(["termframe", "--record"]).unwrap();
    assert!(options.record);
}

#[test]
fn invocation_overrides_and_errors() {
    use crate::cli::Opt;

    let mut settings = Settings::default();
    settings.window.enabled = false;
    settings.rendering.svg.var_palette = config::VarPalette::Off;
    assert!(
        Opt::try_parse_with_settings(&settings, ["termframe", "--window"])
            .unwrap()
            .window
    );
    let opt = Opt::try_parse_with_settings(
        &settings,
        [
            "termframe",
            "-W",
            "90",
            "-W",
            "100",
            "--window",
            "--window=false",
            "--background-opacity",
            "0",
            "--var-palette",
        ],
    )
    .unwrap();
    assert_eq!(opt.width.current, 100.into());
    let settings = opt.patch(settings);
    assert!(!settings.window.enabled);
    assert_eq!(settings.rendering.background_opacity, 0.0.into());
    assert_eq!(
        settings.rendering.svg.var_palette,
        config::VarPalette::Inline
    );
    assert!(Opt::try_parse_with_settings(&settings, ["termframe", "--width", "invalid"]).is_err());
}

#[test]
fn svg_palette_command_line_overrides_configuration() {
    use crate::{
        cli::Opt,
        config::VarPalette::{Inline, Off, Stylesheet},
    };

    let mut settings = Settings::default();
    settings.rendering.svg.var_palette = Stylesheet;
    let parse = |args: &[&str]| {
        Opt::try_parse_with_settings(
            &settings,
            std::iter::once("termframe").chain(args.iter().copied()),
        )
    };
    for (args, expected) in [
        (vec![], Stylesheet),
        (vec!["--var-palette"], Inline),
        (vec!["--var-palette=true"], Inline),
        (vec!["--var-palette=false"], Off),
        (vec!["--var-palette", "off"], Off),
        (vec!["--var-palette=inline"], Inline),
        (
            vec!["--var-palette=false", "--var-palette=stylesheet"],
            Stylesheet,
        ),
    ] {
        assert_eq!(
            parse(&args)
                .unwrap()
                .patch(settings.clone())
                .rendering
                .svg
                .var_palette,
            expected,
            "{args:?}"
        );
    }
    assert!(parse(&["--var-palette=unknown"]).is_err());
}

#[test]
fn bootstrap_process_args_include_the_program_name() {
    assert_eq!(
        super::BootstrapOpt::args().first(),
        std::env::args().next().as_ref()
    );
}

#[test]
fn invocation_overrides_configured_syntax_and_window_settings() {
    use crate::cli::Opt;

    let mut settings = Settings::default();
    settings.syntax.theme = Some(ThemeSetting::Fixed("configured".into()));
    settings.window.style = "configured".into();
    settings.window.margin = Some(PaddingOption::Uniform(4.0.into()));

    let opt = Opt::try_parse_with_settings(
        &settings,
        [
            "termframe",
            "--syntax-theme",
            "cli-theme",
            "--window-style",
            "cli-window",
            "--window-margin",
            "8",
        ],
    )
    .unwrap();

    let patched = opt.patch(settings);
    assert_eq!(patched.syntax.theme.unwrap().to_string(), "cli-theme");
    assert_eq!(patched.window.style, "cli-window");
    assert_eq!(
        patched.window.margin,
        Some(PaddingOption::Uniform(8.0.into()))
    );
}
