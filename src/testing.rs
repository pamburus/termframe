//! Fixtures shared by the unit tests.

// std imports
use std::collections::HashMap;

// local imports
use crate::{
    Convert,
    animation::{self, Capture, CaptureOptions},
    cast::{Event, Recording},
    render::{FontMetrics, FontOptions, FontWeights},
    theme::{Palette, Theme},
};

/// Sampling rate that the tests capture at unless they say otherwise.
pub const FPS: f64 = 20.0;

/// Returns a recording of a small terminal with the given output events.
pub fn recording(events: &[(f64, &str)]) -> Recording {
    Recording {
        width: 20,
        height: 5,
        events: events
            .iter()
            .map(|(time, data)| Event {
                time: *time,
                data: data.to_string(),
            })
            .collect(),
    }
}

/// Returns a dark theme with plain colors.
pub fn test_theme() -> Theme {
    Theme {
        bg: "#101010".parse().unwrap(),
        fg: "#e0e0e0".parse().unwrap(),
        bright_fg: None,
        palette: Palette::default(),
    }
}

/// Returns font options that need no font files.
pub fn test_font() -> FontOptions {
    FontOptions {
        family: vec!["monospace".to_owned()],
        size: 12.0,
        metrics: FontMetrics {
            width: 7.2,
            ascender: 9.6,
            descender: -2.4,
        },
        faces: Vec::new(),
        weights: FontWeights::default(),
    }
}

/// Captures a recording of the given events at the given rate.
pub fn capture_at_fps(events: &[(f64, &str)], fps: f64) -> Capture {
    let theme = test_theme();
    let env = HashMap::new();
    animation::capture(
        &recording(events),
        &CaptureOptions {
            background: theme.bg.convert(),
            foreground: theme.fg.convert(),
            env: &env,
            fps: fps.try_into().unwrap(),
            max_capture_bytes: u64::MAX,
            start_at: 0.0,
        },
    )
    .unwrap()
}

/// Captures a recording of the given events at the default rate.
pub fn capture_events(events: &[(f64, &str)]) -> Capture {
    capture_at_fps(events, FPS)
}

/// Checks that the text is a well-formed XML document.
pub fn assert_well_formed(svg: &str) {
    roxmltree::Document::parse(svg).unwrap_or_else(|error| panic!("invalid SVG: {error}"));
}

/// Returns the rendered SVG with the prefix of its names removed, so assertions can use the plain
/// names.
pub fn plain_names(svg: &str) -> String {
    let start = svg.find("@keyframes ").expect("keyframes") + "@keyframes ".len();
    let prefix = &svg[start..start + "tf00000000-".len()];
    assert!(prefix.starts_with("tf") && prefix.ends_with('-'), "{svg}");
    svg.replace(prefix, "")
}
