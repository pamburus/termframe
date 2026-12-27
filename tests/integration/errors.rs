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

#[cfg(unix)]
#[test]
fn missing_config_is_reported_before_decoding_forwarded_arguments() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing.toml");
    let output = Termframe::new([
        OsStr::new("--config"),
        missing.as_os_str(),
        OsStr::new("--"),
        OsStr::new("echo"),
        OsStr::from_bytes(b"\xff"),
    ])
    .run();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("missing.toml"));
}

#[test]
fn unknown_theme_suggests_listing_available_themes() {
    let output = Termframe::new(["--theme", "one-doubl"]).run();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(
        error.lines().any(|line| {
            line.contains("tip:")
                && line.contains("--list-themes")
                && line.ends_with("to list available themes")
        }),
        "{error}"
    );
}

#[test]
fn config_directory_selects_user_settings() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("config.toml"),
        r#"mode = "invalid-test-mode""#,
    )
    .unwrap();
    let error = Termframe::with_default_config()
        .env("TERMFRAME_CONFIG_DIR", dir.path())
        .arg("--list-themes")
        .error();
    assert!(error.contains("invalid-test-mode"), "{error}");
}
