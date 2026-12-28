//! CLI coverage for animated asciicast rendering.

use std::{ffi::OsStr, fs, path::Path};

use termframe::config::animation::Fps;

use crate::support::termframe::{Termframe, repo_file};

const FIXTURE: &str = "assets/test/input/cast/basic.cast";
const OPTIONS: [&str; 5] = [
    "--mode",
    "dark",
    "--window=false",
    "--font-family",
    "monospace",
];

fn command(extra: &[&str]) -> Termframe {
    Termframe::new(OPTIONS.iter().chain(extra))
}

fn cast_command(path: &Path, extra: &[&str]) -> Termframe {
    Termframe::new(
        OPTIONS
            .iter()
            .map(OsStr::new)
            .chain([OsStr::new("--cast"), path.as_os_str()])
            .chain(extra.iter().map(OsStr::new)),
    )
}

#[test]
fn cast_renders_to_output_file() {
    let dir = tempfile::tempdir().unwrap();
    let output_path = dir.path().join("output.svg");
    let stdout = cast_command(&repo_file(FIXTURE), &["-o", output_path.to_str().unwrap()]).stdout();
    assert!(stdout.is_empty());

    let svg = fs::read_to_string(&output_path).unwrap();
    assert_eq!(
        svg,
        cast_command(&repo_file(FIXTURE), &["-o", "-"]).stdout()
    );
    assert!(svg.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(svg.contains("hello"));
    assert!(svg.contains("world"));
    assert!(svg.contains("@keyframes"));
    assert!(svg.contains("prefers-reduced-motion"));
    assert!(svg.contains("font-family=\"monospace\""));
}

#[test]
fn cast_writes_to_stdout() {
    let svg = cast_command(&repo_file(FIXTURE), &["-o", "-"]).stdout();
    assert!(svg.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(svg.contains("hello"));
    assert!(svg.contains("world"));
}

#[test]
fn cast_rejects_malformed_recording() {
    let dir = tempfile::tempdir().unwrap();
    let cast = dir.path().join("invalid.cast");
    fs::write(&cast, "not a cast header\n").unwrap();

    let output = dir.path().join("existing.svg");
    let render = |input| cast_command(input, &["-o", output.to_str().unwrap()]).error();
    assert!(render(&cast).contains("invalid cast header"));
    assert!(!output.exists());

    fs::write(&output, "original").unwrap();
    assert!(render(&cast).contains("invalid cast header"));
    assert!(render(&dir.path().join("missing.cast")).contains("missing.cast"));
    assert_eq!(fs::read_to_string(output).unwrap(), "original");
}

#[test]
fn cast_reports_malformed_event_with_source_and_line() {
    let dir = tempfile::tempdir().unwrap();
    let cast = dir.path().join("broken.cast");
    fs::write(
        &cast,
        "{\"version\":2,\"width\":80,\"height\":5}\n[0,\"o\",\"hi\"]\n[broken\n",
    )
    .unwrap();
    let output = dir.path().join("existing.svg");
    fs::write(&output, "original").unwrap();
    let args = ["-o", output.to_str().unwrap()];
    for (error, source) in [
        (cast_command(&cast, &args).error(), "broken.cast"),
        (
            cast_command(Path::new("-"), &args)
                .stdin_file(&cast)
                .error(),
            "error reading cast from stdin",
        ),
    ] {
        assert!(error.contains(source), "{error}");
        assert!(error.contains("invalid cast event on line 3"), "{error}");
        assert_eq!(fs::read_to_string(&output).unwrap(), "original");
    }
}

#[test]
fn cast_refuses_to_write_over_its_input() {
    let dir = tempfile::tempdir().unwrap();
    let cast = dir.path().join("demo.cast");
    // A malformed cast makes this fail if parsing runs before the collision check.
    fs::write(&cast, "invalid header\n").unwrap();
    let original = fs::read(&cast).unwrap();
    // Another name for the same file must be refused too.
    let alias = dir.path().join("alias.svg");
    fs::hard_link(&cast, &alias).unwrap();

    for output in [&cast, &alias] {
        let error = cast_command(&cast, &["-o", output.to_str().unwrap()]).error();
        assert!(error.contains("is the cast being rendered"), "{error}");
        assert_eq!(fs::read(&cast).unwrap(), original);
        // The same file given on stdin must be refused as well.
        let error = cast_command(Path::new("-"), &["-o", output.to_str().unwrap()])
            .stdin_file(&cast)
            .error();
        assert!(error.contains("is the cast being rendered"), "{error}");
        assert_eq!(fs::read(&cast).unwrap(), original);
    }
}

#[test]
fn cast_reads_from_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("demo.cast");
    for header in [
        r#"{"version":2,"width":80,"height":5}"#,
        r#"{"version":3,"term":{"cols":80,"rows":5}}"#,
    ] {
        let fixture = format!("{header}\n[0,\"o\",\"hi\"]\n");
        fs::write(&path, &fixture).unwrap();
        let decoded = termframe::cast::parse(std::io::Cursor::new(fixture)).unwrap();
        assert_eq!((decoded.width, decoded.height), (80, 5));
        assert_eq!(
            decoded.events,
            [termframe::cast::Event {
                time: 0.0,
                data: "hi".into()
            }]
        );

        let options = ["--window=true", "-o", "-", "--title", "Cast playback"];
        let stdin = command(&options)
            .arg("--cast")
            .arg("-")
            .stdin_file(&path)
            .stdout();
        let file = cast_command(&path, &options).stdout();
        assert!(file.contains(">Cast playback</text>"), "{file}");
        assert!(file.contains(">hi </tspan>"), "{file}");
        assert_eq!(stdin, file);
    }
}

#[test]
fn cast_reads_from_a_pipe_without_adding_a_title() {
    use std::io::{Write, pipe};

    let (read, mut write) = pipe().unwrap();
    write
        .write_all(b"{\"version\":2,\"width\":80,\"height\":5}\n[0,\"o\",\"piped cast\"]\n")
        .unwrap();
    drop(write);

    let svg = command(&["--cast", "-", "--window=true", "-o", "-"])
        .stdin(read)
        .stdout();
    assert!(svg.contains(">piped </tspan>"), "{svg}");
    assert!(svg.contains(">cast </tspan>"), "{svg}");
    let document = roxmltree::Document::parse(&svg).unwrap();
    assert!(
        !document.descendants().any(|node| {
            node.has_tag_name("text")
                && node.children().any(|child| {
                    child.is_text() && child.text().is_some_and(|text| !text.trim().is_empty())
                })
        }),
        "{svg}"
    );
}

#[test]
fn cast_validates_input_mode_and_idle_limit() {
    for flag in ["--fps", "--max-idle", "--start-at"] {
        assert!(command(&[flag, "100"]).error().contains("--cast"));
    }
    for args in [
        &["--timeout", "5"][..],
        &["--show-command"][..],
        &["--command-prompt", ">"][..],
    ] {
        assert!(
            cast_command(&repo_file(FIXTURE), args)
                .error()
                .contains("cannot be used with")
        );
    }
    let fixture = repo_file(FIXTURE);
    let error = cast_command(&fixture, &["--max-idle", "0"]).error();
    assert!(error.contains("must be greater than zero"), "{error}");
    let svg = cast_command(&fixture, &["--max-idle", "3600"]).stdout();
    let rounded = cast_command(&fixture, &["--max-idle", "3600.0000000000005"]).stdout();
    assert_eq!(rounded, svg);
    let error = cast_command(&fixture, &["--max-idle", "3600.000000001"]).error();
    assert!(error.contains("must be at most 3600 seconds"), "{error}");
    let svg = plain_names(
        &cast_command(
            &fixture,
            &["--max-idle", "0.01", "--fps", &Fps::MAX.to_string()],
        )
        .stdout(),
    );
    assert!(svg.contains("animation:f0 0.02s"));
    for fps in ["0", &(Fps::MAX + 1.0).to_string()] {
        let error = cast_command(&fixture, &["--fps", fps]).error();
        assert!(error.contains(&format!("at most {}", Fps::MAX)), "{error}");
    }
    for flag in ["--fps", "--max-idle", "--start-at"] {
        for invalid in ["NaN", "inf", "1e30"] {
            let error = cast_command(&fixture, &[flag, invalid]).error();
            assert!(error.contains("invalid value"), "{error}");
        }
    }
}

#[test]
fn cast_applies_start_time_and_max_idle() {
    let fixture = repo_file(FIXTURE);
    let svg =
        plain_names(&cast_command(&fixture, &["--start-at", "0.5", "--max-idle", "0.25"]).stdout());
    assert!(svg.contains("animation:f0 0.25s"));
    assert!(!svg.contains("animation:f1"));
    assert!(svg.contains("hello"));
    assert!(svg.contains("world"));

    let svg = plain_names(&cast_command(&fixture, &["--fps", "1"]).stdout());
    assert_eq!(svg.matches("style=\"animation:").count(), 2);
    assert!(svg.contains("animation:f0 2s"));
    assert!(svg.contains("hello"));
    assert!(svg.contains("world"));
}

#[test]
fn cast_takes_animation_settings_from_the_config() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    fs::write(&config, "[animation]\nmax-idle = 0.25\n").unwrap();
    let config = config.to_str().unwrap();
    let fixture = repo_file(FIXTURE);

    let svg =
        plain_names(&cast_command(&fixture, &["--config", config, "--start-at", "0.5"]).stdout());
    assert!(svg.contains("animation:f0 0.25s"), "{svg}");

    // The command line overrides the configuration.
    let svg = plain_names(
        &cast_command(
            &fixture,
            &["--config", config, "--start-at", "0.5", "--max-idle", "0.5"],
        )
        .stdout(),
    );
    assert!(svg.contains("animation:f0 0.5s"), "{svg}");
}

#[test]
fn cast_rejects_animation_settings_out_of_range_in_the_config() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    fs::write(&config, format!("[animation]\nfps = {}\n", Fps::MAX + 1.0)).unwrap();
    let error = cast_command(&repo_file(FIXTURE), &["--config", config.to_str().unwrap()]).error();
    assert!(
        error.contains(&format!("must be positive and at most {}", Fps::MAX)),
        "{error}"
    );
}

#[test]
fn cast_titles_the_window_after_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("demo.cast");
    fs::write(
        &path,
        "{\"version\":2,\"width\":80,\"height\":5}\n[0,\"o\",\"hi\"]\n",
    )
    .unwrap();
    let svg = Termframe::new(["--mode", "dark", "--font-family", "monospace", "--cast"])
        .arg(&path)
        .stdout();
    assert!(svg.contains(">demo.cast</text>"), "{svg}");
}

#[test]
fn cast_reports_the_path_of_a_bad_recording() {
    let error = cast_command(&repo_file("Cargo.toml"), &[]).error();
    assert!(error.contains("Cargo.toml"), "{error}");
}

#[test]
fn cast_samples_at_twenty_fps_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dense.cast");
    fs::write(
        &path,
        concat!(
            "{\"version\":2,\"width\":20,\"height\":5}\n",
            "[0,\"o\",\"A\"]\n",
            "[0.02,\"o\",\"B\"]\n",
            "[0.01,\"o\",\"C\"]\n",
        ),
    )
    .unwrap();
    let svg = plain_names(&cast_command(&path, &[]).stdout());
    assert!(svg.contains("animation:f0 1.05s"));
    assert!(svg.contains("ABC"));
}

#[test]
fn cast_starts_at_an_exact_fractional_timestamp() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("precise.cast");
    for time in ["1.0000000004", "7.5343311512684345"] {
        fs::write(
            &path,
            format!("{{\"version\":2,\"width\":20,\"height\":5}}\n[0,\"o\",\"A\"]\n[{time},\"o\",\"B\"]\n"),
        )
        .unwrap();
        let svg = cast_command(&path, &["--start-at", time]).stdout();
        assert_eq!(svg.matches("style=\"animation:").count(), 1, "{time}");
        assert!(svg.contains("AB"), "{time}");
    }
}

#[test]
fn cast_renders_v3_from_stdin() {
    let svg = plain_names(
        &command(&["--cast", "-", "--start-at", "0.25"])
            .stdin_file("assets/test/input/cast/basic-v3.cast")
            .stdout(),
    );
    assert!(svg.contains("hello"));
    assert!(svg.contains("world"));
    assert!(svg.contains("animation:f0 1.25s"));
}

#[test]
fn cast_drops_invalid_xml_characters_from_rendered_text() {
    let dir = tempfile::tempdir().unwrap();
    let cast = dir.path().join("invalid-xml.cast");
    fs::write(
        &cast,
        concat!(
            "{\"version\":2,\"width\":20,\"height\":5}\n",
            "[0,\"o\",\"A\\ufffeB\\uffffC\"]\n",
        ),
    )
    .unwrap();

    let svg = cast_command(&cast, &[]).stdout();
    roxmltree::Document::parse(&svg).unwrap();
    // A space keeps the cell of each dropped character.
    assert!(svg.contains("A B C"), "{svg}");
}

#[test]
fn cast_crossfade_is_opt_in_and_keeps_the_window_static() {
    let fixture = repo_file(FIXTURE);
    let cut = plain_names(&cast_command(&fixture, &["--window=true"]).stdout());
    let zero =
        plain_names(&cast_command(&fixture, &["--window=true", "--crossfade", "0.0"]).stdout());
    assert_eq!(cut, zero);

    let blend = plain_names(
        &cast_command(
            &fixture,
            &[
                "--window=true",
                "--fps",
                "10",
                "--crossfade",
                "1.0",
                "--background-opacity",
                "0.5",
            ],
        )
        .stdout(),
    );
    let interior = "clip-path=\"url(#anim-window-interior)\"";
    assert!(blend.contains(interior));
    // One window shadow, shared by the frames.
    assert_eq!(blend.matches("-shadow\"").count(), 1, "{blend}");
    let (before_interior, _) = blend.split_once(&format!("<g {interior}>")).unwrap();
    let backdrop_id = before_interior
        .rsplit_once("<use href=\"")
        .unwrap()
        .1
        .strip_suffix("\"/>")
        .unwrap();
    assert_eq!(
        blend
            .matches(&format!("<use href=\"{backdrop_id}\"/>"))
            .count(),
        1
    );
    assert!(blend.contains("animation-timing-function: linear"));
    assert!(
        blend.contains(
            ".crossfade{isolation:isolate}.crossfade>.frame{mix-blend-mode:plus-lighter}"
        )
    );
    assert!(blend.contains(&format!("{interior}>\n<rect class=\"anim-background\"")));
    let (static_layers, frames) = blend.split_once("<g class=\"crossfade\">").unwrap();
    let background = static_layers
        .lines()
        .find(|line| line.starts_with("<rect class=\"anim-background\""))
        .unwrap();
    assert!(background.contains("fill-opacity=\"0.5\""));
    assert!(!frames.contains("fill-opacity=\"0.5\""));
    assert!(!blend.contains("@keyframes anim-background"));
    assert!(blend.contains("prefers-reduced-motion"));

    let windowless = plain_names(&cast_command(&fixture, &["--crossfade", "0.5"]).stdout());
    assert!(windowless.contains("animation-timing-function: linear"));
    assert!(windowless.contains("<g class=\"crossfade\">"));
    assert!(!windowless.contains("anim-window-interior"));
}

#[test]
fn cast_names_are_unique_to_each_image() {
    // Animations inlined into one page must not take each other's timelines or styles.
    let first = cast_command(&repo_file(FIXTURE), &["--crossfade", "0.5"]).stdout();
    let second = cast_command(&repo_file(FIXTURE), &["--crossfade", "0.25"]).stdout();
    let prefixes = [name_prefix(&first), name_prefix(&second)];
    assert_ne!(prefixes[0], prefixes[1]);
    for (svg, prefix) in [(&first, prefixes[0]), (&second, prefixes[1])] {
        for name in [
            "@keyframes {p}f0 ",
            "animation:{p}f0 ",
            ".{p}frame{opacity:0",
            "<g class=\"{p}frame {p}anim-frame-0\"",
            "<g class=\"{p}crossfade\">",
            ".{p}crossfade>.{p}frame{",
        ] {
            let name = name.replace("{p}", prefix);
            assert!(svg.contains(&name), "{name} in {svg}");
        }
        for name in ["@keyframes f0", "animation:f0", ".frame{", "class=\"frame "] {
            assert!(!svg.contains(name), "{name} in {svg}");
        }
    }
}

#[test]
fn cast_crossfade_requires_a_cast_and_a_fraction() {
    assert!(command(&["--crossfade", "0.5"]).error().contains("--cast"));
    let fixture = repo_file(FIXTURE);
    for invalid in ["-0.1", "1.1", "NaN", "inf"] {
        assert!(
            cast_command(&fixture, &[&format!("--crossfade={invalid}")])
                .error()
                .contains("must be between 0 and 1")
        );
    }
}

#[test]
fn cast_crossfade_composites_changing_backgrounds_with_their_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("background.cast");
    fs::write(
        &path,
        concat!(
            "{\"version\":2,\"width\":10,\"height\":2}\n",
            "[0.0,\"o\",\"\\u001b]11;#112233\\u0007hi\"]\n",
            "[0.5,\"o\",\"\\u001b]11;#445566\\u0007\"]\n",
            "[1.0,\"o\",\"!\"]\n",
        ),
    )
    .unwrap();

    let svg = plain_names(&cast_command(&path, &["--fps", "10", "--crossfade", "0.5"]).stdout());
    let outgoing = svg
        .lines()
        .find(|line| line.starts_with("@keyframes f0 "))
        .unwrap();
    let incoming = svg
        .lines()
        .find(|line| line.starts_with("@keyframes f1 "))
        .unwrap();
    for (keyframes, start, end) in [(outgoing, 1, 0), (incoming, 0, 1)] {
        assert!(keyframes.contains(&format!("25% {{ opacity: {start};")));
        let transition = keyframes.split_once("25% {").unwrap().1;
        let (start_stop, end_stop) = transition.split_once("27.5% {").unwrap();
        assert!(start_stop.contains("animation-timing-function: linear"));
        assert!(end_stop.starts_with(&format!(" opacity: {end};")));
        assert!(
            end_stop
                .split_once('}')
                .unwrap()
                .0
                .contains("animation-timing-function: steps(1,end)")
        );
    }
    let final_frame = svg
        .lines()
        .find(|line| line.starts_with("@keyframes f2 "))
        .unwrap();
    for (keyframes, start, end) in [(final_frame, 1, 0), (outgoing, 0, 1)] {
        let (start_stop, end_stop) = keyframes
            .split_once("97.5% {")
            .unwrap()
            .1
            .split_once("100% {")
            .unwrap();
        assert!(start_stop.starts_with(&format!(" opacity: {start};")));
        assert!(start_stop.contains("animation-timing-function: linear"));
        assert!(end_stop.starts_with(&format!(" opacity: {end};")));
    }
    let (decorations, _) = svg.split_once("<g class=\"crossfade\">").unwrap();
    assert!(!decorations.contains("<rect class=\"anim-background\""));
    let document = roxmltree::Document::parse(&svg).unwrap();
    let blend = document
        .descendants()
        .find(|node| node.attribute("class") == Some("crossfade"))
        .unwrap();
    let frames: Vec<_> = blend.children().filter(|node| node.is_element()).collect();
    assert_eq!(frames.len(), 3);
    for (frame, color) in frames.iter().zip(["#112233", "#445566", "#445566"]) {
        let mut elements = frame.children().filter(|node| node.is_element());
        let rectangle = elements.next().unwrap();
        assert!(rectangle.has_tag_name("rect"));
        assert_eq!(rectangle.attribute("class"), Some("anim-background"));
        assert_eq!(rectangle.attribute("fill"), Some(color));
        assert!(elements.next().unwrap().has_tag_name("svg"));
    }
}

#[test]
fn record_and_cast_are_mutually_exclusive() {
    assert!(
        command(&["--record", "--cast", "-"])
            .error()
            .contains("cannot be used with")
    );
}

/// Returns the animated SVG with the prefix of its names removed, so assertions can use the plain
/// names.
fn plain_names(svg: &str) -> String {
    svg.replace(name_prefix(svg), "")
}

/// Returns the prefix that the names in the animated SVG have, unique to the document.
fn name_prefix(svg: &str) -> &str {
    let start = svg.find("@keyframes ").unwrap() + "@keyframes ".len();
    let prefix = &svg[start..start + "tf00000000-".len()];
    assert!(prefix.starts_with("tf") && prefix.ends_with('-'), "{svg}");
    prefix
}

#[cfg(unix)]
mod unix;

#[test]
fn cast_renders_at_recorded_width_without_screenshot_sizing() {
    let dir = tempfile::tempdir().unwrap();
    let render = |width| {
        let path = dir.path().join("grid.cast");
        fs::write(
            &path,
            format!("{{\"version\":2,\"width\":{width},\"height\":5}}\n[0,\"o\",\"hi\"]\n"),
        )
        .unwrap();
        let svg = cast_command(&path, &["--padding", "0"]).stdout();
        svg.split_once(r#"width=""#)
            .unwrap()
            .1
            .split_once('"')
            .unwrap()
            .0
            .parse::<f64>()
            .unwrap()
    };
    assert_eq!(render(40), 2.0 * render(20));
}

#[test]
fn same_file_preflight_does_not_prepare_fonts_or_acquire_redirected_reader() {
    use termframe::{
        app::animate::{self, Appearance, Options, Request},
        config::{Settings, mode::Mode, winstyle::WindowStyleConfig},
        output::Output,
        theme::AdaptiveTheme,
    };

    let path = repo_file(FIXTURE);
    let identity = same_file::Handle::from_path(&path).unwrap();
    let settings = Settings::default();
    let mode = Mode::Dark;
    let request = || Request {
        output: Output::File(path.clone()),
        title: None,
        start_at: 0.0,
    };
    let options = || Options {
        appearance: Appearance {
            drawing: (&settings).into(),
            theme: AdaptiveTheme::default().resolve(mode),
            window: WindowStyleConfig::default().window,
            mode,
        },
        env: &settings.env,
        timing: settings.animation,
    };
    let error = animate::run_file_cast(&path, request(), options(), |_| {
        panic!("fonts prepared before preflight")
    })
    .unwrap_err();
    assert!(error.to_string().contains("is the cast being rendered"));
    let error = animate::run_redirected_cast::<&[u8]>(
        request(),
        options(),
        |_| panic!("fonts prepared before preflight"),
        || panic!("reader acquired before preflight"),
        Some(identity),
    )
    .unwrap_err();
    assert!(error.to_string().contains("is the cast being rendered"));
}

#[test]
fn cast_rejects_png_output_and_preserves_destination() {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("capture.png");
    fs::write(&destination, b"original").unwrap();
    let error = cast_command(&repo_file(FIXTURE), &["-o", destination.to_str().unwrap()]).error();
    assert!(error.contains("animations require SVG output"), "{error}");
    assert_eq!(fs::read(destination).unwrap(), b"original");
}

#[test]
fn cast_honors_the_configured_capture_size() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    fs::write(&config, "[animation]\nmax-capture-size = \"1k\"\n").unwrap();
    let cast = dir.path().join("screen.cast");
    // Even the initial blank grid exceeds 1 KiB in cell storage alone.
    fs::write(
        &cast,
        "{\"version\":2,\"width\":16,\"height\":8}\n[1,\"o\",\"x\"]\n",
    )
    .unwrap();
    let error = cast_command(&cast, &["--config", config.to_str().unwrap()]).error();
    assert!(error.contains("capture memory budget"), "{error}");
}
