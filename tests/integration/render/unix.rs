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
    let output = Termframe::new([
        "--mode",
        "dark",
        "-W",
        "200",
        "--font-family",
        "monospace",
        "--",
        "pwd",
    ])
    .current_dir(&dir)
    .stdout();
    assert!(output.contains(&name), "{output}");
}

#[test]
fn hidden_command_still_supplies_the_default_title() {
    let render = |title| {
        let mut args = vec!["--mode", "dark", "--show-command=false"];
        if let Some(title) = title {
            args.extend(["--title", title]);
        }
        args.extend(["--", "printf", "%s", "hello"]);
        Termframe::new(args).stdout()
    };
    let default = render(None);
    assert!(default.contains(">printf '%s' hello</text>"), "{default}");
    let explicit = render(Some("explicit title"));
    assert!(explicit.contains(">explicit title</text>"), "{explicit}");
    assert!(explicit.contains(">hello </tspan>"), "{explicit}");
    assert!(!explicit.contains("printf"), "{explicit}");
}

#[test]
fn command_uses_initial_pty_size_before_fitting_svg() {
    let render = |width, height| {
        Termframe::new([
            "--mode",
            "dark",
            "--window=false",
            "--show-command=false",
            "-W",
            width,
            "-H",
            height,
            "--",
            "sh",
            "-c",
            "set -- $(stty size) && printf 'PTY=%sx%s' \"$2\" \"$1\"",
        ])
        .stdout()
    };

    let fitted = render("20..80:4@41", "4..40:2@11");
    assert!(fitted.contains("PTY=44x12"), "{fitted}");
    let fixed = render("20", "4");
    assert!(fixed.contains("PTY=20x4"), "{fixed}");
    assert_eq!(fitted.lines().next(), fixed.lines().next());
}

#[test]
fn command_uses_pty_output_with_redirected_stdin() {
    let input = repo_file("assets/test/input/cast/basic.cast");
    let output = Termframe::new(["--show-command=false", "--", "echo", "pty output"])
        .stdin_file(input)
        .stdout();
    assert!(output.contains("pty output"), "{output}");
    assert!(!output.contains("hello"), "{output}");
}

fn timed_command() -> Termframe {
    Termframe::new([
        "--mode",
        "dark",
        "--show-command=false",
        "--window=false",
        "--timeout",
        "1",
        "--",
        "sh",
        "-c",
        "printf partial; exec sleep 10",
    ])
    .default_logging()
}

#[test]
fn timeout_warns_on_stderr_and_preserves_partial_output() {
    let (svg, stderr) = timed_command().success();
    assert!(svg.contains("partial"), "{svg}");
    assert!(!svg.contains("timed out"), "{svg}");
    assert!(stderr.contains("command timed out after 1s"), "{stderr}");
    assert!(stderr.contains("--timeout"), "{stderr}");
}

#[test]
fn timeout_preserves_partial_output_when_stderr_is_full() {
    let (_reader, stderr) = crate::support::termframe::full_pipe();
    let output = timed_command().recording().stderr(stderr).run();
    assert!(output.status.success());
    let svg = String::from_utf8(output.stdout).unwrap();
    assert!(svg.contains("partial"), "{svg}");
}

#[test]
fn failed_spawn_is_not_recovered_as_a_timeout() {
    let output = Termframe::new([
        "--mode",
        "dark",
        "--",
        "/nonexistent/termframe-session-test",
    ])
    .default_logging()
    .run();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!stderr.contains("timed out"), "{stderr}");
}
