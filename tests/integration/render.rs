mod destination;

use tiny_skia::Pixmap;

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
    assert!(svg.contains(r#"font-family="FixtureText,"#), "{svg}");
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
    let run = |fonts: &dyn Fn(
        &str,
        Option<termframe::font::TitleLayout<'_>>,
    ) -> termframe::error::Result<FontOptions>| {
        let mut input = BufReader::with_capacity(2, "demo".as_bytes());
        screenshot::run(
            Request {
                source: Source::Redirected(&mut input),
                width: settings.terminal.width,
                height: settings.terminal.height,
                title: Some("TitleMarker".into()),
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

    let fail = || run(&|_, _| Err(anyhow::anyhow!("font provider failed").into())).unwrap_err();
    assert_eq!(fail().to_string(), "font provider failed");
    assert!(!path.exists());

    std::fs::write(&path, "existing SVG").unwrap();
    assert_eq!(fail().to_string(), "font provider failed");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "existing SVG");

    let observed_destination = Rc::new(Cell::new(false));
    run(&|content, title| {
        assert_eq!(title.unwrap().text, "TitleMarker");
        let path = path.clone();
        let observed_destination = Rc::clone(&observed_destination);
        assert!(content.contains("demo"), "{content:?}");
        assert!(!content.contains("TitleMarker"), "{content:?}");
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
                unicode_range: None,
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
fn inline_palette_is_local_to_each_terminal() {
    for window in ["--window", "--window=false"] {
        for (mode, fg) in [("dark", "#dcdfe4"), ("light", "#383a42")] {
            let svg = Termframe::new(["--mode", mode, window, "--var-palette"])
                .stdin_file("assets/test/input/sample.ansi")
                .stdout();
            let doc = roxmltree::Document::parse(&svg).unwrap();
            let terminal = doc
                .descendants()
                .find(|n| n.attribute("class") == Some("terminal"))
                .unwrap();
            let style = terminal.attribute("style").unwrap();
            assert!(style.contains(&format!("--fg:{fg};")), "{style}");
            assert!(style.contains("--c-"), "{style}");
            assert!(svg.contains(r#"fill="var(--fg)""#));
            assert!(!svg.contains(".terminal {"));
        }
    }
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
fn bundled_window_styles_render_in_both_modes() {
    use roxmltree::Document;

    let mut styles: Vec<_> = std::fs::read_dir(repo_file("assets/window-styles"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    styles.sort();
    assert!(!styles.is_empty());

    for path in styles {
        let style = path.file_stem().unwrap().to_str().unwrap();
        for mode in ["dark", "light"] {
            let svg = Termframe::new(["--window-style", style, "--mode", mode])
                .stdin_file("assets/test/input/sample.ansi")
                .stdout();
            let document =
                Document::parse(&svg).unwrap_or_else(|error| panic!("{style} {mode}: {error}"));
            let root = document.root_element();
            assert!(
                root.has_tag_name(("http://www.w3.org/2000/svg", "svg")),
                "{style} {mode}"
            );
            assert!(
                root.descendants().any(|node| node.has_tag_name("tspan")),
                "{style} {mode}"
            );
        }
    }
}

#[test]
fn still_svg_links_fonts_by_default() {
    let svg = Termframe::new(["--mode", "dark"])
        .stdin_file("assets/test/input/sample.ansi")
        .stdout();
    let font =
        url::Url::from_file_path(repo_file("assets/test/input/fonts/FixtureText.woff2")).unwrap();
    assert!(svg.contains(&format!("src: url({font})")));
    assert!(!svg.contains("data:font/"));
}

#[test]
fn offline_fonts_render_distinct_glyphs() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("glyph.txt");
    // Compare pixels at the same cell origin so positioning cannot hide identical outlines.
    let render = |ch: char| {
        std::fs::write(&input, ch.to_string()).unwrap();
        let output = Termframe::new([
            "--window=false",
            "--mode",
            "dark",
            "-W",
            "2",
            "-H",
            "1",
            "-f",
            "png",
        ])
        .stdin_file(&input)
        .run();
        assert!(output.status.success(), "{output:?}");
        Pixmap::decode_png(&output.stdout).unwrap().take()
    };
    let blank = render(' ');
    let mut images = Vec::new();
    for ch in "gYw01⠁⠃\u{e5fb}\u{f115}".chars() {
        let pixels = render(ch);
        assert!(pixels != blank, "blank glyph for {ch:?}");
        assert!(!images.contains(&pixels), "duplicate glyph for {ch:?}");
        images.push(pixels);
    }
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
            // Linked file URLs would put the checkout path into the SVG.
            let stdout = Termframe::new([
                "--mode",
                mode,
                "--embed-fonts",
                "true",
                "-o",
                output.to_str().unwrap(),
            ])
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

#[test]
fn png_options_require_png_output() {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("capture.svg");
    std::fs::write(&destination, b"original").unwrap();
    for (flag, value) in [("--scale", "2"), ("--base-dpi", "144")] {
        let error = Termframe::new([flag, value, "-o"])
            .arg(&destination)
            .stdin_file("assets/test/input/sample.ansi")
            .error();
        assert!(
            error.contains(&format!("{flag} requires PNG output")),
            "{error}"
        );
    }
    assert_eq!(std::fs::read(destination).unwrap(), b"original");
}

#[test]
fn png_scale_and_dpi_must_be_positive_and_finite() {
    for (flag, value) in [
        ("--scale", "0"),
        ("--base-dpi", "NaN"),
        ("--scale", "invalid"),
        ("--base-dpi", "-1"),
        ("--scale", "-1.5"),
    ] {
        let error = Termframe::new([flag, value, "-o", "output.png"]).error();
        assert!(
            error.contains("expected a positive finite number"),
            "{error}"
        );
    }
}

#[cfg(unix)]
#[test]
fn invalid_png_density_rejects_command_before_starting_it() {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("capture.png");
    let marker = directory.path().join("ran");
    std::fs::write(&destination, b"original").unwrap();
    let error = Termframe::new(["--base-dpi", "1e9", "-o"])
        .arg(&destination)
        .arg("--")
        .arg("touch")
        .arg(&marker)
        .error();
    assert!(
        error.contains("PNG DPI is outside the supported range"),
        "{error}"
    );
    assert!(!marker.exists());
    assert_eq!(std::fs::read(destination).unwrap(), b"original");
}

#[test]
fn macos_divider_occupies_the_last_header_pixel_at_double_scale() {
    let dir = tempfile::tempdir().unwrap();
    for (mode, contrast) in [("dark", 7), ("light", -26)] {
        let png = dir.path().join(format!("{mode}.png"));
        Termframe::new([
            "--window-style",
            "macos",
            "--mode",
            mode,
            "--scale",
            "2",
            "-H",
            "2",
            "-o",
        ])
        .arg(&png)
        .stdin_file(repo_file("assets/test/input/sample.ansi"))
        .success();
        let image = Pixmap::decode_png(&std::fs::read(&png).unwrap()).unwrap();
        // Sample away from buttons and corners. The terminal starts after the margin and header.
        let top = (16 + 32) * 2;
        let rgb = |y| {
            let pixel = image.pixel(image.width() / 2, y).unwrap();
            [pixel.red(), pixel.green(), pixel.blue()].map(i16::from)
        };
        // Allow one level of rounding in alpha compositing.
        for (line, header) in rgb(top - 1).into_iter().zip(rgb(top - 2)) {
            let delta = line - header;
            assert!((delta - contrast).abs() <= 1, "{mode} contrast was {delta}");
        }
        assert_eq!(rgb(top), rgb(top + 1), "{mode}");
    }
}

#[test]
fn png_renders_window_styles_and_terminal_decorations() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("styled.ansi");
    std::fs::write(
        &input,
        "\x1b[1mBold\x1b[0m \x1b[3mItalic\x1b[0m \x1b[9mStrike\x1b[0m\n\
         \x1b[4:2mDouble\x1b[0m \x1b[4:3mWavy\x1b[0m \x1b[4:4mDotted\x1b[0m \x1b[4:5mDashed\x1b[0m\n\
         ◍◻◼◽◾❖⦿⬒⬓⬔⬕⬖⬗⬘⬙⬚⬛⬜⬝⬞⬥⬦⬧⬨⬩⬪⬫\n",
    ).unwrap();
    let png = dir.path().join("bare.png");
    Termframe::new(["--window=false", "-o"])
        .arg(&png)
        .stdin_file(&input)
        .success();
    let bare = Pixmap::decode_png(&std::fs::read(&png).unwrap()).unwrap();
    // The bundled styles add their header height and top and bottom margins.
    for (style, frame_height) in [
        ("compact", 24 + 8 + 8),
        ("macos", 32 + 16 + 48),
        ("macos-sequoia", 28 + 16 + 48),
    ] {
        let png = dir.path().join(format!("{style}.png"));
        Termframe::new([
            "--title",
            "PNG & window",
            "--mode",
            "dark",
            "--scale",
            "2",
            "--background-opacity",
            "0.7",
            "--window-style",
            style,
            "-o",
        ])
        .arg(&png)
        .stdin_file(&input)
        .success();
        let image = Pixmap::decode_png(&std::fs::read(&png).unwrap()).unwrap();
        assert_eq!(image.height(), bare.height() + frame_height * 2, "{style}");
        assert!(image.pixels().iter().any(|pixel| pixel.alpha() == 0));
        assert!(image.pixels().iter().any(|pixel| pixel.alpha() == 255));
        assert!(
            image
                .pixels()
                .iter()
                .any(|pixel| (1..255).contains(&pixel.alpha()))
        );
    }
    let window = Pixmap::decode_png(&std::fs::read(dir.path().join("macos.png")).unwrap()).unwrap();

    // The macOS style places the close button near (48, 32) in artwork units.
    let close_button = (56..74).any(|y| {
        (86..106).any(|x| {
            window.pixel(x, y).is_some_and(|pixel| {
                pixel.alpha() == 255 && pixel.red() > 220 && pixel.green() < 140
            })
        })
    });
    assert!(
        close_button,
        "the macOS title bar should contain its red close button"
    );
}

#[cfg(unix)]
#[test]
fn png_staging_works_with_a_read_only_umask() {
    use std::{fs, os::unix::fs::PermissionsExt, process::Command};

    let dir = tempfile::tempdir().unwrap();
    let png = dir.path().join("screenshot.png");
    // Change the umask only in the child so concurrent tests are unaffected.
    let mut command = Command::new("sh");
    crate::support::termframe::isolate_environment(|name, value| match value {
        Some(value) => {
            command.env(name, value);
        }
        None => {
            command.env_remove(name);
        }
    });
    let output = command
        .args([
            "-c",
            "umask 0222; printf sample | exec \"$1\" --config - --config assets/test/input/fonts/offline.toml -o \"$2\"",
            "sh",
        ])
        .arg(env!("CARGO_BIN_EXE_termframe"))
        .arg(&png)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(Pixmap::decode_png(&fs::read(&png).unwrap()).is_ok());
    assert_eq!(
        fs::metadata(&png).unwrap().permissions().mode() & 0o777,
        0o444
    );
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}

#[test]
fn png_stdout_matches_file_with_explicit_format_and_last_values() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("capture.PNG");
    let render =
        |args: &[&str]| Termframe::new(["-W", "4", "-H", "1", "--mode", "dark"].iter().chain(args));
    assert!(render(&["-o"]).arg(&file).stdout().is_empty());
    let expected = std::fs::read(&file).unwrap();
    tiny_skia::Pixmap::decode_png(&expected).unwrap();
    for args in [
        &["-f", "png"][..],
        &[
            "--format",
            "svg",
            "-f",
            "png",
            "-o",
            "-",
            "--scale",
            "1",
            "--scale",
            "2",
            "--base-dpi",
            "96",
            "--base-dpi",
            "72",
        ],
    ] {
        let result = render(args).run();
        assert!(result.status.success());
        assert!(result.stdout == expected);
    }
    for name in ["capture", "capture.svg"] {
        let destination = dir.path().join(name);
        render(&["--format", "png", "-o"])
            .arg(&destination)
            .success();
        assert!(std::fs::read(destination).unwrap() == expected);
    }
    render(&["-f", "svg", "-o"]).arg(&file).success();
    assert!(std::fs::read_to_string(file).unwrap().starts_with("<svg"));
}

#[test]
fn png_rejects_explicit_svg_options_but_accepts_svg_settings() {
    for flag in ["--var-palette", "--embed-fonts", "--subset-fonts"] {
        let error = Termframe::new(["-f", "png", flag, "false"]).error();
        assert!(
            error.contains(&format!("{flag} requires SVG output")),
            "{error}"
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("defaults.toml");
    std::fs::write(
        &config,
        "[rendering.svg]\nembed-fonts = true\nsubset-fonts = true\nvar-palette = true\n",
    )
    .unwrap();
    let result = Termframe::new(["-f", "png", "--config"]).arg(&config).run();
    assert!(result.status.success());
    tiny_skia::Pixmap::decode_png(&result.stdout).unwrap();
}

#[test]
fn animation_rejects_png_options_even_without_a_png_filename() {
    for args in [
        ["--cast", "-", "--scale", "2"],
        ["--cast", "-", "-f", "png"],
        ["--record", "--base-dpi", "72", "--"],
    ] {
        let error = Termframe::new(args).error();
        assert!(error.contains("animations require SVG output"), "{error}");
    }
}

#[cfg(unix)]
#[test]
fn png_command_capture_replaces_only_the_destination_link() {
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("command.png");
    let alias = dir.path().join("original");
    std::fs::write(&destination, b"original").unwrap();
    std::fs::hard_link(&destination, &alias).unwrap();
    Termframe::new([
        "--window=false",
        "--show-command=false",
        "-W",
        "4",
        "-H",
        "1",
        "-o",
    ])
    .arg(&destination)
    .arg("--")
    .arg("printf")
    .arg(r"\033[48;2;16;122;233m  ")
    .success();
    assert_eq!(std::fs::read(alias).unwrap(), b"original");
    let image = Pixmap::decode_png(&std::fs::read(destination).unwrap()).unwrap();
    let pixel = image.pixel(image.width() / 3, image.height() / 2).unwrap();
    assert_eq!([pixel.red(), pixel.green(), pixel.blue()], [16, 122, 233]);
}
