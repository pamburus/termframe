use std::time::Duration;

use super::*;
use crate::config::Settings;

#[test]
fn default_settings_hold_the_animation_defaults() {
    let animation = Settings::default().animation;
    assert_eq!(animation.fps.get(), 20.0);
    assert_eq!(animation.crossfade, Crossfade(0.0));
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
    assert_eq!("1".parse::<Crossfade>().unwrap(), Crossfade(1.0));
    assert_eq!("0.5".parse::<Crossfade>().unwrap().seconds(Fps(10.0)), 0.05);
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
    assert_eq!(
        "0.25".parse::<MaxIdle>().unwrap().get(),
        Duration::from_millis(250)
    );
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
    assert_eq!(Fps(29.97).to_string(), "29.97");
    assert_eq!(Crossfade(0.0).to_string(), "0");
    assert_eq!(MaxIdle(Duration::from_millis(1500)).to_string(), "1.5");
}

#[test]
fn settings_accept_integers_and_floats() {
    let settings = Settings::load([crate::config::Source::string(
        "[animation]\nfps = 30\ncrossfade = 0.5\nmax-idle = 2",
        ::config::FileFormat::Toml,
    )])
    .unwrap();
    assert_eq!(settings.animation.fps.get(), 30.0);
    assert_eq!(settings.animation.crossfade, Crossfade(0.5));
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
