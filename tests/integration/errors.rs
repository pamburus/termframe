use crate::support::termframe::Termframe;

#[test]
fn unknown_syntax_theme_is_rejected() {
    let output = Termframe::new([
        "--mode",
        "dark",
        "--show-command",
        "--syntax-theme",
        "no-such-theme",
        "--",
        "echo",
        "hello",
    ])
    .run();
    assert_eq!(output.status.code(), Some(1));
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("unknown theme: no_such_theme"), "{error}");
}

#[test]
fn missing_font_file_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let font = dir.path().join("missing-font.ttf");
    let config = dir.path().join("missing-font.toml");
    // Serialized by the TOML library, so any path is quoted and escaped as TOML requires.
    let font = toml::Value::String(font.to_str().unwrap().to_owned());
    std::fs::write(
        &config,
        format!("[[fonts]]\nfamily = \"Missing Font\"\nfiles = [{font}]\n"),
    )
    .unwrap();
    let error = Termframe::new([
        "--config",
        config.to_str().unwrap(),
        "--mode",
        "dark",
        "--font-family",
        "Missing Font",
    ])
    .error();
    assert!(error.contains("failed to load font"), "{error}");
    assert!(error.contains("missing-font.ttf"), "{error}");
}
