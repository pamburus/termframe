//! CLI coverage for animated asciicast rendering.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_termframe")
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets/test/input/cast")
        .join(name)
}

fn temp_dir(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("termframe-cast-{}-{name}", std::process::id()))
}

fn run_cast(cast: &Path, extra: &[&str]) -> Output {
    let home = temp_dir("home");
    fs::create_dir_all(home.join(".config")).unwrap();
    fs::create_dir_all(home.join(".cache")).unwrap();

    let mut command = Command::new(binary());
    command
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .arg("--config")
        .arg("-")
        .arg("--mode")
        .arg("dark")
        .arg("--window=false")
        .arg("--font-family")
        .arg("monospace")
        .arg("--cast")
        .arg(cast);
    command.args(extra);
    command.output().expect("failed to run termframe")
}

#[test]
fn cast_renders_to_output_file() {
    let dir = temp_dir("file");
    fs::create_dir_all(&dir).unwrap();
    let output_path = dir.join("output.svg");

    let output = run_cast(
        &fixture("basic.cast"),
        &["-o", output_path.to_str().unwrap()],
    );
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let svg = fs::read_to_string(&output_path).unwrap();
    assert!(svg.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(svg.contains("hello"));
    assert!(svg.contains("world"));
    assert!(svg.contains("@keyframes"));
    assert!(svg.contains("prefers-reduced-motion"));
    assert!(svg.contains("font-family=\"monospace\""));

    fs::remove_dir_all(&dir).ok();
}

#[test]
fn cast_writes_to_stdout() {
    let output = run_cast(&fixture("basic.cast"), &["-o", "-"]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let svg = String::from_utf8(output.stdout).unwrap();
    assert!(svg.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(svg.contains("hello"));
    assert!(svg.contains("world"));
}

#[test]
fn cast_rejects_malformed_recording() {
    let dir = temp_dir("invalid");
    fs::create_dir_all(&dir).unwrap();
    let cast = dir.join("invalid.cast");
    fs::write(&cast, "not a cast header\n").unwrap();

    let output = run_cast(&cast, &["-o", "-"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("invalid cast header"), "stderr: {stderr}");

    fs::remove_dir_all(&dir).ok();
}
