use crate::support::termframe::{Termframe, repo_file};

#[test]
fn geometric_symbols_use_builtin_paths_by_default() {
    const SYMBOLS: &str = "◍◻◼◽◾❖⦿⬒⬓⬔⬕⬖⬗⬘⬙⬚⬛⬜⬝⬞⬥⬦⬧⬨⬩⬪⬫";
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("geometric.txt");
    std::fs::write(&input, format!("A{SYMBOLS}Z")).unwrap();

    let (svg, stderr) = Termframe::new(["--mode", "dark"])
        .stdin_file(&input)
        .success();
    assert!(!stderr.contains("font not found"), "{stderr}");
    assert!(svg.contains(r#"font-family="JetBrains Mono,"#), "{svg}");
    assert_eq!(
        svg.matches(") scale(").count(),
        SYMBOLS.chars().count(),
        "{svg}"
    );
    for ch in SYMBOLS.chars() {
        assert!(!svg.contains(ch), "{ch:?} was emitted as text: {svg}");
    }
    assert!(svg.contains(">A") && svg.contains("Z </tspan>"), "{svg}");
    assert!(!svg.contains("Noto Sans Symbols"), "{svg}");

    let svg = Termframe::new(["--builtin-glyphs", "false"])
        .stdin_file(&input)
        .stdout();
    assert!(svg.contains('⬝'), "{svg}");
    assert!(!svg.contains(") scale("), "{svg}");
}

#[test]
fn geometric_symbols_with_modifiers_remain_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("geometric-modifiers.txt");
    let emoji = "⬛\u{FE0F}";
    let combining = "⬝\u{0301}";
    std::fs::write(&input, format!("{emoji} {combining} ⬝")).unwrap();

    let svg = Termframe::new(["--mode", "dark"])
        .stdin_file(input)
        .stdout();
    for grapheme in [emoji, combining] {
        assert!(svg.contains(grapheme), "{svg}");
    }
    assert_eq!(svg.matches(") scale(").count(), 1, "{svg}");
}

#[test]
fn library_screenshot_uses_buffered_input_and_caller_fonts() {
    use std::{cell::Cell, io::BufReader, rc::Rc};

    use termframe::{
        app::screenshot::{self, Request, Source},
        appearance::Appearance,
        config::{Settings, mode::Mode, winstyle::WindowStyleConfig},
        output::Output,
        render::{CharSetFn, FontFace, FontMetrics, FontOptions, FontWeight},
        theme::AdaptiveTheme,
    };

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("library.svg");
    let settings = Settings::default();
    let mode = Mode::Dark;
    let run = |fonts: &dyn Fn(&str) -> termframe::error::Result<FontOptions>| {
        let mut input = BufReader::with_capacity(2, "demo".as_bytes());
        screenshot::run(
            Request {
                source: Source::Redirected(&mut input),
                width: settings.terminal.width,
                height: settings.terminal.height,
                title: None,
                output: Output::File(path.clone()),
            },
            screenshot::Options {
                appearance: Appearance {
                    drawing: (&settings).into(),
                    theme: AdaptiveTheme::default().resolve(mode),
                    window: WindowStyleConfig::default().window,
                    mode,
                },
                env: settings.env.clone(),
                syntax: settings.syntax.clone(),
            },
            fonts,
        )
    };

    let fail = || run(&|_| Err(anyhow::anyhow!("font provider failed").into())).unwrap_err();
    assert_eq!(fail().to_string(), "font provider failed");
    assert!(!path.exists());

    std::fs::write(&path, "existing SVG").unwrap();
    assert_eq!(fail().to_string(), "font provider failed");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "existing SVG");

    let observed_destination = Rc::new(Cell::new(false));
    run(&|content| {
        let path = path.clone();
        let observed_destination = Rc::clone(&observed_destination);
        assert!(content.contains("demo"), "{content:?}");
        Ok(FontOptions {
            family: vec!["controlled-monospace".into()],
            size: 12.0,
            metrics: FontMetrics {
                width: 7.2,
                ascender: 9.6,
                descender: -2.4,
            },
            faces: vec![FontFace {
                family: "controlled-monospace".into(),
                weight: FontWeight::Normal,
                style: None,
                url: "font.woff2".into(),
                format: None,
                chars: Rc::new(CharSetFn::new(move |_| {
                    assert_eq!(std::fs::read(&path).unwrap(), b"existing SVG");
                    observed_destination.set(true);
                    true
                })),
                metrics_match: true,
            }],
            weights: Default::default(),
        })
    })
    .unwrap();

    assert!(observed_destination.get());
    let svg = std::fs::read_to_string(path).unwrap();
    assert!(svg.contains("<svg"));
    assert!(svg.contains("demo"));
    assert!(svg.contains("controlled-monospace"));
}

#[test]
fn still_svg_matches_between_stdout_and_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("output.svg");
    let render = |output| {
        Termframe::new(["--mode", "dark", "-o", output])
            .stdin_file("assets/test/input/sample.ansi")
            .stdout()
    };
    assert!(render(path.to_str().unwrap()).is_empty());
    assert_eq!(std::fs::read(&path).unwrap(), render("-").as_bytes());
}

#[test]
fn still_svg_uses_terminal_default_colors() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("colors.ansi");
    std::fs::write(&input, "\x1b]10;#00ff00\x07\x1b]11;#ff0000\x07demo").unwrap();
    let svg = Termframe::new(["--mode", "dark", "-o", "-"])
        .stdin_file(&input)
        .stdout();

    assert!(svg.contains("fill=\"#00ff00\""), "{svg}");
    assert!(svg.contains("fill=\"#ff0000\""), "{svg}");
}

#[test]
fn still_svg_reports_a_destination_open_failure() {
    let dir = tempfile::tempdir().unwrap();
    let output = Termframe::new(["--mode", "dark", "-o"])
        .arg(dir.path())
        .stdin_file("assets/test/input/sample.ansi")
        .run();

    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
    assert!(dir.path().is_dir());
}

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
    .env("TERMFRAME_DEBUG_LOG", "trace,termframe::app=off")
    .success();
    assert!(
        errors.contains(" DEBUG termframe] logging initialized"),
        "{errors}"
    );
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
mod unix;

#[test]
fn widened_constrained_render_matches_fixed_width() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("wrap.txt");
    std::fs::write(&input, "abcdefghijklm\n").unwrap();
    let render = |width| {
        Termframe::new([
            "--mode",
            "dark",
            "--window=false",
            "-H",
            "auto",
            "-W",
            width,
        ])
        .stdin_file(&input)
        .stdout()
    };
    let narrow = render("5");
    let wide = render("10");
    let fitted = render("5..10@5");
    let dimension = |svg: &str, attribute: &str| {
        let root = svg.lines().next().unwrap();
        root.split_once(attribute)
            .unwrap()
            .1
            .split_once('"')
            .unwrap()
            .0
            .parse::<f64>()
            .unwrap()
    };
    let height = |svg: &str| dimension(svg, r#"height=""#);
    let width = |svg: &str| dimension(svg, r#"width=""#);
    assert_eq!(width(&fitted), width(&wide));
    assert!(height(&narrow) > height(&wide));
    assert_eq!(fitted, wide);
}

#[test]
fn reverse_video_spaces_keep_their_background_during_reflow() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("reverse-video.txt");
    let render = |width| {
        Termframe::new([
            "--mode",
            "dark",
            "--window=false",
            "-W",
            width,
            "-H",
            "auto",
        ])
        .stdin_file(&input)
        .stdout()
    };

    for (text, width, background) in [
        ("\x1b[7m       \x1b[0m", "7", "M0,0 H4.2 V1.2 H0 Z"),
        ("ab\x1b[7m       \x1b[0m", "9", "M1.2,0 H5.4 V1.2 H1.2 Z"),
    ] {
        std::fs::write(&input, text).unwrap();
        let fixed = render(width);
        assert!(fixed.contains(r##"<svg fill="#dcdfe4""##), "{fixed}");
        assert!(fixed.contains(&format!(r#"d="{background}""#)), "{fixed}");
        assert_eq!(render("5..10@5"), fixed);
    }
}
