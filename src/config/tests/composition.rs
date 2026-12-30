//! An unrelated model using only declarations. Keep the model free of
//! handwritten parsers, validators, schema overrides and format handling.

use schemars::JsonSchema;
use serde::Deserialize;

use crate::config::{
    ByIndex, CssColor, Ordered, Selective,
    load::{Format, parse},
    mode::Mode,
    types::{Bounded, Percentage, PositiveNumber},
};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Chart {
    ticks: Ordered<PositiveNumber>,
    tracks: Selective<Vec<Track>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Track {
    color: CssColor,
    opacity: Percentage,
    shift: Bounded<i16, -20, 20>,
    points: Ordered<[Bounded<u8, 0, 10>; 2], ByIndex<1>>,
    highlights: Option<Vec<CssColor>>,
}

const TOML: &str = r#"ticks = [1, 1.5, 2]
[tracks]
light = []
[[tracks.dark]]
color = "red"
opacity = 80
shift = -20
points = [[9, 2], [1, 3]]
highlights = ["blue"]
"#;

#[test]
fn a_new_model_needs_no_field_adapters() {
    let yaml = r#"ticks: [1, 1.5, 2]
tracks:
  light: []
  dark:
    - color: red
      opacity: 80
      shift: -20
      points: [[9, 2], [1, 3]]
      highlights: [blue]
"#;
    for (format, input) in [(Format::Toml, TOML), (Format::Yaml, yaml)] {
        let chart = parse::<Chart>(input, format).unwrap();
        assert_eq!(chart.ticks[1].f32(), 1.5);
        assert!(chart.tracks.resolve(Mode::Light).is_empty());
        let track = &chart.tracks.resolve(Mode::Dark)[0];
        assert_eq!(track.color.to_rgba8(), [255, 0, 0, 255]);
        assert_eq!(track.opacity.get(), 80);
        assert_eq!(*track.shift, -20);
        assert_eq!(*track.points[1][1], 3);
        assert!(
            matches!(track.highlights.as_deref(), Some([color]) if color.to_rgba8() == [0, 0, 255, 255])
        );
        let error = parse::<Chart>(&input.replace("[1, 3]", "[1, 1]"), format)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("tracks.dark[0].points[1][1]") && error.contains("key decreases"),
            "{error}"
        );
        if format == Format::Toml {
            assert!(error.contains("line 8, column 23"), "{error}");
        }
    }
}

#[test]
fn schema_and_loader_share_local_constraints() {
    use serde_json::json;

    let schema = serde_json::to_value(schemars::schema_for!(Chart)).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let chart = json!({"ticks":[1,2], "tracks":[{
        "color":"red", "opacity":100, "shift":20, "points":[[0,0],[1,10]]
    }]});
    for (path, value, valid) in [
        ("/ticks/0", json!(0), false),
        ("/tracks/0/color", json!(123), false),
        ("/tracks/0/shift", json!(-21), false),
        ("/tracks/0/shift", json!(21), false),
        ("/tracks/0/points/1/1", json!(11), false),
        ("/tracks/0/opacity", json!(101), false),
        ("/tracks/0/opacity", json!(0), true),
    ] {
        let mut input = chart.clone();
        *input.pointer_mut(path).unwrap() = value;
        assert_eq!(validator.is_valid(&input), valid, "{input}");
        assert_eq!(
            parse::<Chart>(&input.to_string(), Format::Json).is_ok(),
            valid,
            "{input}"
        );
    }
    let mut unordered = chart;
    unordered["ticks"] = json!([2, 1]);
    assert!(validator.is_valid(&unordered));
    assert!(parse::<Chart>(&unordered.to_string(), Format::Json).is_err());
}
