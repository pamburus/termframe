use super::*;

#[test]
fn validates_unicode_ranges() {
    let range = UnicodeRange::try_from("u+0, U+41-43, U+10FFFF".to_owned()).unwrap();
    for ch in ['\0', 'A', 'B', 'C', char::MAX] {
        assert!(range.contains(ch));
    }
    assert!(!range.contains('D'));
    for invalid in [
        "",
        "41",
        "U+",
        "U+41,",
        "U+41-",
        "U+42-41",
        "U+110000",
        "U+0000041",
        "U++1",
        "U+1;src:url(x)",
    ] {
        assert!(
            UnicodeRange::try_from(invalid.to_owned()).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn malformed_file_ranges_cannot_become_unrestricted() {
    for value in [
        r#"{"source":"a.ttf","unicode-range":"U+51-41"}"#,
        r#"{"source":"a.ttf","unicode-range":"U+41","typo":true}"#,
    ] {
        let error = serde_json::from_str::<FontSource>(value).unwrap_err();
        assert!(error.to_string().contains("unicode-range"));
    }
}
