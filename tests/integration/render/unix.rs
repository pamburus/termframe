//! Rendering coverage that runs Unix commands.

use super::*;

// Windows has no `echo` executable to run in the pseudo-terminal.
#[test]
fn command_is_shown_with_syntax_highlighting() {
    let output =
        Termframe::new(["--mode", "dark", "--show-command", "--", "echo", "hello"]).stdout();
    assert!(output.contains(">echo hello</text>"), "{output}");
    assert!(
        output.contains(r#"font-weight="bold">echo</tspan>"#),
        "{output}"
    );
}

// Windows has no `echo` executable to run in the pseudo-terminal.
#[test]
fn command_is_shown_without_syntax_highlighting() {
    let output = Termframe::new([
        "--mode",
        "dark",
        "--show-command",
        "--syntax-theme",
        "-",
        "--",
        "echo",
        "hello",
    ])
    .stdout();
    assert!(output.contains(">echo </tspan>"), "{output}");
    assert!(
        !output.contains(r#"font-weight="bold">echo</tspan>"#),
        "{output}"
    );
}

#[test]
fn command_capture_retains_output_from_an_alternate_screen() {
    let output = Termframe::new([
        "--mode",
        "dark",
        "--window=false",
        "--show-command=false",
        "--",
        "printf",
        "PRIMARY\\033[?1049hALTERNATE\\033[?1049l",
    ])
    .stdout();
    assert!(output.contains("PRIMARYALTERNATE"), "{output}");
}

#[test]
fn command_runs_in_the_current_directory() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path().canonicalize().unwrap();
    let name = dir.file_name().unwrap().to_str().unwrap().to_owned();
    let output = Termframe::new(["--mode", "dark", "-W", "200", "--", "pwd"])
        .current_dir(&dir)
        .stdout();
    assert!(output.contains(&name), "{output}");
}
