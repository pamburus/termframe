use super::*;
use crate::config::theme::ThemeConfig;

#[test]
fn test_from_buf_yaml_format() {
    // Test YAML format parsing to cover line 175
    let yaml_data = b"---\ntags: []\ntheme:\n  colors:\n    background: \"#000000\"\n    foreground: \"#ffffff\"\n    palette: {}";
    let result = ThemeConfig::from_buf(yaml_data, Format::Yaml);
    assert!(result.is_ok());
}

#[test]
fn preserve_native_document_errors() {
    assert_eq!(parse::<u8>("1\n---\n2\n", Format::Yaml).unwrap(), 1);
    assert!(parse::<u8>("1\n---\ninvalid", Format::Yaml).is_err());
    assert!(parse::<u8>("[", Format::Yaml).is_err());
    assert!(parse::<u8>("1 2", Format::Json).is_err());
    assert!(matches!(
        parse::<u8>("false", Format::Json),
        Err(ParseError::Json(_))
    ));
}

#[test]
fn ordinary_fields_keep_scalar_types_and_paths() {
    #[derive(Debug, serde::Deserialize)]
    struct Row {
        label: String,
        sizes: Vec<Option<u8>>,
    }
    let input = "label: '123'\nsizes: [null, 44]";
    let row = parse::<Row>(input, Format::Yaml).unwrap();
    assert_eq!(row.label, "123");
    assert_eq!(row.sizes, [None, Some(44)]);
    for (value, expected) in [
        (input.replace("'123'", "123"), "label"),
        (input.replace("44", "300"), "sizes[1]"),
        (input.replace("44", "-256"), "sizes[1]"),
        (input.replace("44", "18446744073709551616"), "sizes[1]"),
    ] {
        let error = parse::<Row>(&value, Format::Yaml).unwrap_err();
        assert!(
            matches!(&error, ParseError::Setting {path,..} if path == expected),
            "{error}"
        );
    }
}

#[test]
fn wide_toml_integers_reach_the_requested_type() {
    #[derive(serde::Deserialize)]
    struct Limits {
        low: i128,
        high: u128,
    }
    let limits = parse::<Limits>(
        &format!("low = {}\nhigh = {}", i128::MIN, u128::MAX),
        Format::Toml,
    )
    .unwrap();
    assert_eq!((limits.low, limits.high), (i128::MIN, u128::MAX));
}

#[test]
fn json_retains_typed_map_keys() {
    let map = parse::<HashMap<u8, String>>(r#"{"1":"red"}"#, Format::Json).unwrap();
    assert_eq!(map[&1], "red");
}

#[test]
fn yaml_visitor_errors_keep_the_innermost_position() {
    type Flags = HashMap<String, Vec<bool>>;
    let input = "flags: [true, 7]\n";
    let native = yaml_peg::serde::from_str::<Flags>(input).unwrap_err();
    assert_ne!(native.pos, 0);
    let error = parse::<Flags>(input, Format::Yaml).unwrap_err();
    assert!(
        matches!(&error, ParseError::Setting{path,source}
            if path == "flags[1]" && matches!(source.as_ref(), ParseError::Yaml(e) if e.pos == native.pos)
        ),
        "{error}"
    );
}
