// Cargo exposes executable paths for binaries but not examples. Compile the
// example into this integration test and supply its arguments directly.
include!("examples/tidy-themes.rs");

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::{Value, json};
use tempfile::tempdir;

fn invoke(root: &Path, args: &[&str]) -> Output {
    Command::new(std::env::current_exe().unwrap())
        // Libtest filters double as argv. One selects default mode, two
        // supply the theme directory and alias file to the example.
        .args(args)
        .env("RUST_TEST_NOCAPTURE", "1")
        .current_dir(root)
        .env("TIDY_THEMES_TEST_CHILD", "1")
        .output()
        .unwrap()
}

#[test]
fn default_paths() {
    if std::env::var_os("TIDY_THEMES_TEST_CHILD").is_some() {
        return main();
    }

    let root = tempdir().unwrap();
    let themes = root.path().join("assets/themes");
    fs::create_dir_all(&themes).unwrap();
    check_themes(
        root.path(),
        &themes,
        &themes.join(".aliases.json"),
        &["default_paths"],
    );
}

fn check_themes(root: &Path, themes: &Path, aliases: &Path, args: &[&str]) {
    let name = if cfg!(unix) {
        "Paper: Crane"
    } else {
        "Paper - Crane"
    };
    fs::write(themes.join(format!("{name}.toml")), "theme").unwrap();

    let output = invoke(root, args);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        fs::read_to_string(themes.join("Paper - Crane.toml")).unwrap(),
        "theme"
    );
    let aliases = fs::read(aliases).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&aliases).unwrap(),
        json!({"paper-crane": "Paper - Crane"})
    );
}

#[test]
fn explicit_paths() {
    if std::env::var_os("TIDY_THEMES_TEST_CHILD").is_some() {
        return main();
    }

    let root = tempdir().unwrap();
    let themes = root.path().join("explicit_paths");
    fs::create_dir(&themes).unwrap();
    check_themes(
        root.path(),
        &themes,
        &root.path().join("aliases.json"),
        &["explicit_paths", "aliases.json"],
    );
}

#[test]
fn invalid_aliases() {
    let root = tempdir().unwrap();
    let themes = root.path().join("assets/themes");
    fs::create_dir_all(&themes).unwrap();
    fs::write(themes.join(".aliases.json"), "invalid").unwrap();

    let output = invoke(root.path(), &["default_paths"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("Failed to parse existing aliases file"),
        "{stderr}"
    );
    assert!(stderr.contains("Caused by:"), "{stderr}");
}
