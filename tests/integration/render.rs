use crate::support::termframe::{Termframe, repo_file};

#[test]
fn golden_outputs_match() {
    let dir = tempfile::tempdir().unwrap();
    let mut failed = Vec::new();
    let mut inputs: Vec<_> = std::fs::read_dir(repo_file("assets/test/input"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ansi"))
        .collect();
    inputs.sort();
    assert!(!inputs.is_empty());
    for mode in ["dark", "light"] {
        for input in &inputs {
            let name = input.file_stem().unwrap().to_str().unwrap();
            let golden = repo_file(format!("assets/test/output/{mode}/{name}.svg"));
            // A checkout that ignores the LF setting in .gitattributes may still convert the golden files to CRLF.
            let expected = std::fs::read_to_string(&golden)
                .unwrap()
                .replace("\r\n", "\n");
            let output = dir.path().join(format!("{mode}-{name}.svg"));
            let stdout = Termframe::new(["--mode", mode, "-o", output.to_str().unwrap()])
                .stdin_file(input)
                .stdout();
            assert!(stdout.is_empty(), "{mode}/{name} is also written to stdout");
            let actual = std::fs::read_to_string(&output).unwrap();
            if let Some(difference) = first_difference(&expected, &actual) {
                failed.push(format!("{mode}/{name}: {difference}"));
            }
        }
    }
    assert!(
        failed.is_empty(),
        "output differs from assets/test/output:\n{}",
        failed.join("\n")
    );
}

/// Describes the first line where `actual` differs from `expected`, if any.
fn first_difference(expected: &str, actual: &str) -> Option<String> {
    let mut expected_lines = expected.split('\n');
    let mut actual_lines = actual.split('\n');
    for number in 1.. {
        match (expected_lines.next(), actual_lines.next()) {
            (None, None) => return None,
            (expected, actual) if expected != actual => {
                return Some(format!(
                    "line {number}: expected {expected:?}, got {actual:?}"
                ));
            }
            _ => {}
        }
    }
    unreachable!()
}

#[test]
fn empty_input_renders_empty_window() {
    let output = Termframe::new(["--mode", "dark"]).stdout();
    assert!(output.starts_with("<svg "), "{output}");
    assert!(output.trim_end().ends_with("</svg>"), "{output}");
}

// Windows has no `echo` executable to run in the pseudo-terminal.
#[cfg(unix)]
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
#[cfg(unix)]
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
fn trace_log_is_written() {
    let (_, errors) = Termframe::new([
        "--mode",
        "dark",
        "-W",
        "80",
        "-H",
        "24",
        "--embed-fonts",
        "true",
        "--subset-fonts",
        "true",
    ])
    .stdin_file("assets/test/input/sample.ansi")
    .env("TERMFRAME_DEBUG_LOG", "trace")
    .success();
    assert!(errors.contains(" TRACE "), "{errors}");
    assert!(errors.contains("to be embedded"), "{errors}");
}

#[test]
fn height_with_maximum_only_limits_lines() {
    let height = |args: &[&str]| {
        let output = Termframe::new(["--mode", "dark"].iter().chain(args))
            .stdin_file("assets/test/input/sample.ansi")
            .stdout();
        let value = output.split_once(r#"height=""#).unwrap().1;
        value.split_once('"').unwrap().0.parse::<f64>().unwrap()
    };
    assert!(height(&["-H", "..3"]) < height(&[]));
}

#[test]
fn characters_xml_does_not_allow_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input.txt");
    std::fs::write(&input, "x\u{FFFE}y\u{FFFF}z\n").unwrap();
    let output = Termframe::new(["--mode", "dark", "--title", "a\u{1}b\u{1F}c"])
        .stdin_file(&input)
        .stdout();
    let allowed = |c: char| matches!(c, '\t' | '\n' | '\r' | ' '..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..);
    assert!(output.chars().all(allowed), "{output:?}");
    assert!(output.contains(">abc</text>"), "{output}");
    for ch in ["x", "y", "z"] {
        assert!(output.contains(&format!(">{ch}")), "{output}");
    }
}

#[cfg(unix)]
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
