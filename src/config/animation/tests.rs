use std::time::Duration;

use super::*;
use crate::config::Settings;

#[test]
fn default_settings_hold_the_animation_defaults() {
    let animation = Settings::default().animation;
    assert_eq!(animation.max_capture_size.bytes(), 268_435_456);
    assert_eq!(animation.fps.get(), 20.0);
    assert_eq!(animation.crossfade, Crossfade::try_from(0.0).unwrap());
    assert_eq!(animation.max_idle.get(), Duration::from_secs(1));
}

#[test]
fn fps_accepts_positive_rates_up_to_the_limit() {
    assert_eq!("0.5".parse::<Fps>().unwrap().get(), 0.5);
    assert_eq!(Fps::MAX.to_string().parse::<Fps>().unwrap().get(), Fps::MAX);
    for value in [
        "0",
        "-1",
        "NaN",
        "inf",
        "1e-300",
        &(Fps::MAX + 1.0).to_string(),
    ] {
        assert_eq!(value.parse::<Fps>(), Err(Error::FpsOutOfRange), "{value}");
    }
    assert_eq!("fast".parse::<Fps>(), Err(Error::NotANumber));
}

#[test]
fn crossfade_accepts_a_fraction_of_a_frame() {
    assert_eq!(
        "1".parse::<Crossfade>().unwrap(),
        Crossfade::try_from(1.0).unwrap()
    );
    assert_eq!(
        "0.5"
            .parse::<Crossfade>()
            .unwrap()
            .seconds(Fps::try_from(10.0).unwrap()),
        0.05
    );
    for value in ["-0.1", "1.1", "NaN"] {
        assert_eq!(
            value.parse::<Crossfade>(),
            Err(Error::CrossfadeOutOfRange),
            "{value}"
        );
    }
}

#[test]
fn max_idle_accepts_a_positive_number_of_seconds() {
    let idle = "0.25".parse::<MaxIdle>().unwrap();
    assert_eq!(idle.as_millis(), 250);
    assert_eq!(idle.get(), Duration::from_millis(250));
    assert_eq!("0".parse::<MaxIdle>(), Err(Error::ZeroMaxIdle));
    for value in ["-1", "inf", "NaN"] {
        assert_eq!(
            value.parse::<MaxIdle>(),
            Err(Error::InvalidSeconds),
            "{value}"
        );
    }
}

#[test]
fn values_display_as_they_are_written() {
    assert_eq!(Fps::try_from(29.97).unwrap().to_string(), "29.97");
    assert_eq!(Crossfade::try_from(0.0).unwrap().to_string(), "0");
    assert_eq!(MaxIdle::try_from(1.5).unwrap().to_string(), "1.5");
}

#[test]
fn settings_accept_integers_and_floats() {
    let settings = Settings::load([crate::config::Source::string(
        "[animation]\nfps = 30\ncrossfade = 0.5\nmax-idle = 2",
        ::config::FileFormat::Toml,
    )])
    .unwrap();
    assert_eq!(settings.animation.fps.get(), 30.0);
    assert_eq!(
        settings.animation.crossfade,
        Crossfade::try_from(0.5).unwrap()
    );
    assert_eq!(settings.animation.max_idle.get(), Duration::from_secs(2));
}

#[test]
fn settings_reject_values_out_of_range() {
    let error = Settings::load([crate::config::Source::string(
        format!("[animation]\nfps = {}", Fps::MAX + 1.0),
        ::config::FileFormat::Toml,
    )])
    .unwrap_err();
    assert!(
        format!("{error:#}").contains(&format!("must be positive and at most {}", Fps::MAX)),
        "{error:#}"
    );
}

#[test]
fn settings_keep_positive_max_idle_at_nanosecond_resolution() {
    for value in ["1e-300", "4.9e-10", "5e-10", "9.9e-10", "1e-9"] {
        let settings = Settings::load([crate::config::Source::string(
            format!("[animation]\nmax-idle = {value}"),
            ::config::FileFormat::Toml,
        )])
        .unwrap();
        assert_eq!(
            settings.animation.max_idle.get(),
            Duration::from_nanos(1),
            "{value}"
        );
    }
}

#[test]
fn max_idle_schema_checks_seconds_and_settings_check_rounded_duration() {
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../../../schema/json/config.schema.json")).unwrap();
    let validator = jsonschema::draft7::new(&schema).unwrap();

    for (value, schema_accepts, expected_duration) in [
        ("0", false, None),
        ("4.9e-10", true, Some(Duration::from_nanos(1))),
        ("1e-9", true, Some(Duration::from_nanos(1))),
        ("3599.999", true, Some(Duration::from_millis(3_599_999))),
        ("3600", true, Some(Duration::from_hours(1))),
        ("3600.0000000000005", false, Some(Duration::from_hours(1))),
        ("3600.000000001", false, None),
    ] {
        let seconds: f64 = value.parse().unwrap();
        let config = serde_json::json!({ "animation": { "max-idle": seconds } });
        assert_eq!(validator.is_valid(&config), schema_accepts, "{value}");

        for (text, format) in [
            (
                format!("[animation]\nmax-idle = {value}"),
                ::config::FileFormat::Toml,
            ),
            (
                format!(r#"{{"animation": {{"max-idle": {value}}}}}"#),
                ::config::FileFormat::Json,
            ),
        ] {
            let duration = Settings::load([crate::config::Source::string(text, format)])
                .ok()
                .map(|settings| settings.animation.max_idle.get());
            assert_eq!(duration, expected_duration, "{value}");
        }
    }
}

#[test]
fn capture_size_uses_binary_units_and_positive_bytes() {
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../../../schema/json/config.schema.json")).unwrap();
    let validator = jsonschema::draft7::new(&schema).unwrap();
    for (value, expected) in [
        ("1", 1),
        ("512k", 524_288),
        ("256m", 268_435_456),
        ("256 MiB", 268_435_456),
        ("1G", 1_073_741_824),
        ("1.5g", 1_610_612_736),
    ] {
        let config = serde_json::json!({"animation": {"max-capture-size": value}});
        assert!(validator.is_valid(&config), "{value}");
        let settings = Settings::load([crate::config::Source::string(
            format!("[animation]\nmax-capture-size = \"{value}\""),
            ::config::FileFormat::Toml,
        )])
        .unwrap();
        assert_eq!(
            settings.animation.max_capture_size.bytes(),
            expected,
            "{value}"
        );
    }
    for value in [
        "1",
        "true",
        r#""""#,
        r#""0m""#,
        r#""-1g""#,
        r#""bogus""#,
        r#""18446744073709551616""#,
    ] {
        assert!(
            Settings::load([crate::config::Source::string(
                format!("[animation]\nmax-capture-size = {value}"),
                ::config::FileFormat::Toml,
            )])
            .is_err(),
            "{value}"
        );
    }
}
