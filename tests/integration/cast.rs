//! CLI coverage for animated asciicast rendering.

use std::{ffi::OsStr, fs, path::Path};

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
    fs::write(&output, "original").unwrap();
    let error = cast_command(&cast, &["-o", output.to_str().unwrap()]).error();
    assert!(error.contains("invalid cast header"), "{error}");
    assert_eq!(fs::read_to_string(output).unwrap(), "original");
}

#[test]
fn cast_refuses_to_write_over_its_input() {
    let dir = tempfile::tempdir().unwrap();
    let cast = dir.path().join("demo.cast");
    fs::copy(repo_file(FIXTURE), &cast).unwrap();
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

#[cfg(unix)]
#[test]
fn cast_writes_to_a_named_pipe() {
    use std::{io::Read, sync::mpsc, thread, time::Duration};

    let dir = tempfile::tempdir().unwrap();
    let fifo = dir.path().join("output.svg");
    nix::unistd::mkfifo(&fifo, nix::sys::stat::Mode::S_IRWXU).unwrap();
    let reader = {
        let fifo = fifo.clone();
        thread::spawn(move || {
            let mut svg = String::new();
            fs::File::open(fifo)
                .unwrap()
                .read_to_string(&mut svg)
                .unwrap();
            svg
        })
    };
    let (done, finished) = mpsc::channel();
    let writer = {
        let fifo = fifo.clone();
        thread::spawn(move || {
            let output = cast_command(&repo_file(FIXTURE), &["-o", fifo.to_str().unwrap()]).run();
            let _ = done.send(());
            output
        })
    };
    if finished.recv_timeout(Duration::from_secs(10)).is_err() {
        // Let termframe finish so that it doesn't outlive the test: give the pipe a writer, then a reader.
        drop(fs::OpenOptions::new().write(true).open(&fifo));
        drop(fs::read(&fifo));
        panic!("termframe blocked on an output that is a named pipe");
    }
    let output = writer.join().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(reader.join().unwrap().contains("hello"));
}

#[test]
fn cast_reads_from_stdin() {
    let stdin = command(&["--cast", "-", "-o", "-"])
        .stdin_file(FIXTURE)
        .stdout();
    let file = cast_command(&repo_file(FIXTURE), &["-o", "-"]).stdout();
    assert_eq!(stdin, file);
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
    let svg =
        plain_names(&cast_command(&fixture, &["--max-idle", "0.01", "--fps", "120"]).stdout());
    assert!(svg.contains("animation:f0 0.02s"));
    for fps in ["0", "121"] {
        let error = cast_command(&fixture, &["--fps", fps]).error();
        assert!(error.contains("at most 120"), "{error}");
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
    let interior = "clip-path=\"url(#cast-window-interior)\"";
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
    assert!(blend.contains(&format!("{interior}>\n<rect class=\"cast-background\"")));
    let (static_layers, frames) = blend.split_once("<g class=\"crossfade\">").unwrap();
    let background = static_layers
        .lines()
        .find(|line| line.starts_with("<rect class=\"cast-background\""))
        .unwrap();
    assert!(background.contains("fill-opacity=\"0.5\""));
    assert!(!frames.contains("fill-opacity=\"0.5\""));
    assert!(!blend.contains("@keyframes cast-background"));
    assert!(blend.contains("prefers-reduced-motion"));

    let windowless = plain_names(&cast_command(&fixture, &["--crossfade", "0.5"]).stdout());
    assert!(windowless.contains("animation-timing-function: linear"));
    assert!(windowless.contains("<g class=\"crossfade\">"));
    assert!(!windowless.contains("cast-window-interior"));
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
            "<g class=\"{p}frame {p}cast-frame-0\"",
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
    let (decorations, _) = svg.split_once("<g class=\"crossfade\">").unwrap();
    assert!(!decorations.contains("<rect class=\"cast-background\""));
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
        assert_eq!(rectangle.attribute("class"), Some("cast-background"));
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

#[cfg(unix)]
#[test]
fn record_streams_v3_to_svg_with_playback_options() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let recorder = dir.path().join("asciinema");
    fs::write(
        &recorder,
        r#"#!/bin/sh
[ "$1" = record ] && [ "$2" = --output-format ] && [ "$3" = asciicast-v3 ] || exit 2
[ "$4" = --overwrite ] && [ "$5" = --quiet ] && [ "$6" = --command ] || exit 3
[ "$7" = "printf 'hi there'" ] && [ -p "$8" ] || exit 4
/bin/cat "$RECORD_FIXTURE" > "$8"
"#,
    )
    .unwrap();
    fs::set_permissions(&recorder, fs::Permissions::from_mode(0o700)).unwrap();
    let fixture = dir.path().join("stream.cast");
    let mut contents = String::from("{\"version\":3,\"term\":{\"cols\":20,\"rows\":3}}\n");
    contents.push_str("[0,\"o\",\"hello\"]\n");
    // Exceeds the pipe buffer so waiting for the recorder before reading would hang.
    contents.push_str(&"[0,\"i\",\"ignored padding\"]\n".repeat(10_000));
    contents.push_str("[0.2,\"o\",\" world\"]\n");
    fs::write(&fixture, contents).unwrap();

    let output = command(&[
        "--record",
        "-o",
        "-",
        "--fps",
        "10",
        "--crossfade",
        "1",
        "--",
        "printf",
        "hi there",
    ])
    .env("PATH", dir.path())
    .env("RECORD_FIXTURE", &fixture)
    .run_recording();
    let status = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{status}");
    let svg = plain_names(&String::from_utf8(output.stdout).unwrap());
    assert!(svg.starts_with("<?xml "));
    assert!(status.contains("::: Started termframe recording session with asciinema"));
    assert!(status.contains("::: SVG output: stdout"));
    assert!(status.contains("::: The SVG will be rendered when the command exits"));
    assert!(!status.contains("recording.cast"));
    assert!(svg.contains("hello"));
    assert!(svg.contains("world"));
    assert!(svg.contains("<g class=\"crossfade\">"));
    assert!(!svg.contains("ignored padding"));
}

#[cfg(unix)]
const RECORDED_HEADER: &str = r#"{"version":3,"term":{"cols":20,"rows":3}}"#;

/// Records a cast with `header` and one output event using a fake asciinema that runs
/// `after` once the cast is written, and writes the SVG to a directory that doesn't exist.
#[cfg(unix)]
fn record_to_unwritable_output(
    header: &str,
    after: &str,
) -> (tempfile::TempDir, std::process::Output) {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let recorder = dir.path().join("asciinema");
    fs::write(
        &recorder,
        format!(
            "#!/bin/sh\nprintf '%s\\n%s\\n' '{header}' '[0,\"o\",\"kept\"]' > \"$6\"\n{after}\n"
        ),
    )
    .unwrap();
    fs::set_permissions(&recorder, fs::Permissions::from_mode(0o700)).unwrap();
    let temp = dir.path().join(SAVED_RECORDING_DIR);
    fs::create_dir(&temp).unwrap();
    let output = dir.path().join("missing").join("demo.svg");
    let result = command(&["--record", "-o", output.to_str().unwrap()])
        .env("PATH", dir.path())
        .env("TMPDIR", &temp)
        // A debug log filter from the environment must not hide the warning when the recording can't be saved.
        .env("TERMFRAME_DEBUG_LOG", "warn")
        .run_recording();
    assert!(!result.status.success());
    (dir, result)
}

/// The temporary directory of the recordings that [`record_to_unwritable_output`] makes.
/// Its name has a space and a line break, so the printed command must quote the path for a shell
/// and print it as is.
#[cfg(unix)]
const SAVED_RECORDING_DIR: &str = "tmp dir\nnext line";

/// Returns the recording that termframe reports to have saved in the test's temporary directory.
#[cfg(unix)]
fn saved_recording(dir: &Path, error: &str) -> std::path::PathBuf {
    let saved: Vec<_> = fs::read_dir(dir.join(SAVED_RECORDING_DIR))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "cast"))
        .collect();
    let [saved] = saved.as_slice() else {
        panic!("expected one saved recording: {saved:?}\n{error}");
    };
    let tip = format!("the recording was saved to {}; use ", saved.display());
    let argument = (|| {
        // The option is highlighted, so style codes may surround it.
        let option = error.split_once(&tip)?.1;
        let option = option.strip_prefix("\u{1b}[1m").unwrap_or(option);
        let command = option.strip_prefix("--cast")?;
        let command = command.strip_prefix("\u{1b}[0m").unwrap_or(command);
        Some(
            command
                .strip_prefix(' ')?
                .split_once(" to render it again\n")?
                .0,
        )
    })()
    .unwrap_or_else(|| panic!("no replay tip for {saved:?}\n{error}"));
    // A shell must read the argument back as the whole path, whatever characters it has.
    let parsed = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(format!("printf '%s' {argument}"))
        .output()
        .unwrap();
    assert!(parsed.status.success(), "{error}");
    assert_eq!(
        String::from_utf8(parsed.stdout).unwrap(),
        saved.to_str().unwrap(),
        "{error}"
    );
    assert!(
        fs::read_to_string(saved)
            .unwrap()
            .contains("[0,\"o\",\"kept\"]")
    );
    saved.clone()
}

#[cfg(unix)]
#[test]
fn record_saves_the_session_when_the_svg_cannot_be_written() {
    let (dir, result) = record_to_unwritable_output(RECORDED_HEADER, "");
    let error = String::from_utf8(result.stderr).unwrap();
    let saved = saved_recording(dir.path(), &error);
    let rendered = cast_command(&saved, &[]).stdout();
    assert!(rendered.contains("kept"));
}

#[cfg(unix)]
#[test]
fn record_saves_the_session_when_asciinema_fails() {
    let (dir, result) = record_to_unwritable_output(RECORDED_HEADER, "exit 3");
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains("asciinema recording failed"), "{error}");
    saved_recording(dir.path(), &error);
}

#[cfg(unix)]
#[test]
fn record_saves_the_session_when_its_terminal_is_too_large() {
    let header = r#"{"version":3,"term":{"cols":2001,"rows":1000}}"#;
    let (dir, result) = record_to_unwritable_output(header, "");
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains("maximum supported"), "{error}");
    saved_recording(dir.path(), &error);
}

#[cfg(unix)]
#[test]
fn record_keeps_nothing_when_asciinema_writes_nothing() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let recorder = dir.path().join("asciinema");
    fs::write(&recorder, "#!/bin/sh\nexit 9\n").unwrap();
    fs::set_permissions(&recorder, fs::Permissions::from_mode(0o700)).unwrap();
    let temp = dir.path().join("tmp");
    fs::create_dir(&temp).unwrap();
    let result = command(&["--record"])
        .env("PATH", dir.path())
        .env("TMPDIR", &temp)
        .run_recording();
    assert!(!result.status.success());
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(!error.contains("the recording was saved"), "{error}");
    assert!(fs::read_dir(&temp).unwrap().next().is_none());
}

#[cfg(unix)]
#[test]
fn record_reports_when_the_session_cannot_be_saved() {
    // Replace the temporary directory with a file once the recording is complete,
    // so saving fails whatever the privileges of the user running the tests.
    let (_dir, result) = record_to_unwritable_output(
        RECORDED_HEADER,
        "/bin/rm -rf \"$TMPDIR\" && : > \"$TMPDIR\"",
    );
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains("failed to save the recording"), "{error}");
}

#[cfg(unix)]
#[test]
fn record_finishes_when_stderr_is_not_drained() {
    use std::{io::Write, os::unix::fs::PermissionsExt};

    use nix::{
        fcntl::{FcntlArg, OFlag, fcntl},
        unistd::pipe,
    };

    let dir = tempfile::tempdir().unwrap();
    let recorder = dir.path().join("asciinema");
    fs::write(
        &recorder,
        "#!/bin/sh\nprintf '%s\\n%s\\n' '{\"version\":3,\"term\":{\"cols\":20,\"rows\":3}}' '[0,\"o\",\"done\"]' > \"$6\"\n",
    )
    .unwrap();
    fs::set_permissions(&recorder, fs::Permissions::from_mode(0o700)).unwrap();

    // Fill a pipe that nobody reads, so the start notice cannot be written.
    let (_reader, writer) = pipe().unwrap();
    fcntl(&writer, FcntlArg::F_SETFL(OFlag::O_NONBLOCK)).unwrap();
    let mut stderr = fs::File::from(writer);
    while stderr.write(&[0; 4096]).is_ok() {}
    fcntl(&stderr, FcntlArg::F_SETFL(OFlag::empty())).unwrap();

    let output = dir.path().join("recorded.svg");
    let result = command(&["--record", "-o", output.to_str().unwrap()])
        .env("PATH", dir.path())
        // Keep the start notice as the only write to stderr.
        .env("TERMFRAME_DEBUG_LOG", "off")
        .stderr(stderr)
        .run_recording();
    assert!(result.status.success(), "{}", result.status);
    assert!(fs::read_to_string(output).unwrap().contains("done"));
}

#[cfg(unix)]
#[test]
fn record_reports_a_recorder_failure_without_writing_svg() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let recorder = dir.path().join("asciinema");
    fs::write(&recorder, "#!/bin/sh\nexit 9\n").unwrap();
    fs::set_permissions(&recorder, fs::Permissions::from_mode(0o700)).unwrap();
    let output = dir.path().join("failed.svg");
    let result = command(&["--record", "-o", output.to_str().unwrap()])
        .env("PATH", dir.path())
        .run_recording();
    assert!(!result.status.success());
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains(&format!("::: SVG output: {}", output.display())));
    assert!(error.contains(
        "The SVG will be rendered when the session ends; in a shell, press Ctrl+D or type 'exit'"
    ));
    assert!(error.contains("asciinema recording failed"));
    assert!(!output.exists());
}

#[cfg(unix)]
#[test]
fn record_drains_malformed_stream_and_preserves_output() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let recorder = dir.path().join("asciinema");
    fs::write(
        &recorder,
        "#!/bin/sh\nexec /bin/cat \"$RECORD_FIXTURE\" > \"$6\"\n",
    )
    .unwrap();
    fs::set_permissions(&recorder, fs::Permissions::from_mode(0o700)).unwrap();
    let fixture = dir.path().join("malformed.cast");
    fs::write(
        &fixture,
        format!("invalid header\n{}", "padding\n".repeat(131_072)),
    )
    .unwrap();
    let output = dir.path().join("existing.svg");
    fs::write(&output, "keep me").unwrap();

    let result = command(&["--record", "-o", output.to_str().unwrap()])
        .env("PATH", dir.path())
        .env("RECORD_FIXTURE", &fixture)
        // The session is saved when it can't be rendered; keep that file in the test directory.
        .env("TMPDIR", dir.path())
        .run_recording();
    assert!(!result.status.success());
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains("invalid cast header"), "{error}");
    assert_eq!(fs::read_to_string(output).unwrap(), "keep me");
}

#[cfg(unix)]
#[test]
fn terminating_termframe_reaps_the_recorder_and_removes_its_pipe() {
    use std::os::unix::{fs::PermissionsExt, process::ExitStatusExt};

    use nix::{
        errno::Errno,
        sys::signal::{Signal, kill},
        unistd::Pid,
    };

    let dir = tempfile::tempdir().unwrap();
    let recorder = dir.path().join("asciinema");
    fs::write(
        &recorder,
        r#"#!/bin/sh
trap 'printf "graceful" > "$STOPPED"; exit 0' TERM
printf '%s\n%s\n' "$$" "$6" > "$READY"
while :; do /bin/sleep 0.02; done
"#,
    )
    .unwrap();
    fs::set_permissions(&recorder, fs::Permissions::from_mode(0o700)).unwrap();
    let ready = dir.path().join("ready");
    let stopped = dir.path().join("stopped");
    let output = dir.path().join("interrupted.svg");
    let mut recorder_state = None;
    let result = command(&["--record", "-o", output.to_str().unwrap()])
        .env("PATH", dir.path())
        .env("READY", &ready)
        .env("STOPPED", &stopped)
        .run_recording_with(|parent| {
            if recorder_state.is_some() {
                return;
            }
            let Ok(info) = fs::read_to_string(&ready) else {
                return;
            };
            let Some((pid, pipe)) = info
                .strip_suffix('\n')
                .and_then(|info| info.split_once('\n'))
            else {
                return;
            };
            recorder_state = Some((
                Pid::from_raw(pid.parse().unwrap()),
                std::path::PathBuf::from(pipe),
            ));
            kill(Pid::from_raw(parent.try_into().unwrap()), Signal::SIGTERM).unwrap();
        });
    let (recorder, pipe) = recorder_state.unwrap();
    let recorder_status = kill(recorder, None);
    if recorder_status.is_ok() {
        let _ = kill(recorder, Signal::SIGKILL);
    }
    assert_eq!(recorder_status, Err(Errno::ESRCH), "recorder still running");
    assert!(!pipe.exists());
    assert_eq!(fs::read_to_string(stopped).unwrap(), "graceful");
    assert!(!output.exists());
    assert_eq!(result.status.signal(), Some(Signal::SIGTERM as i32));
}

#[cfg(unix)]
#[test]
fn forced_recorder_shutdown_restores_tty_with_an_inherited_fifo_writer() {
    use std::{
        os::unix::fs::PermissionsExt,
        thread,
        time::{Duration, Instant},
    };

    use nix::{
        errno::Errno,
        sys::signal::{Signal, kill},
        unistd::Pid,
    };
    use portable_pty::{CommandBuilder, PtySize, native_pty_system};

    let dir = tempfile::tempdir().unwrap();
    let recorder = dir.path().join("asciinema");
    fs::write(
        &recorder,
        r#"#!/bin/sh
trap '' TERM
stty raw -echo || exit 2
exec 3>"$6"
/bin/sleep 5 &
printf '%s\n%s\n%s\n%s\n' "$PPID" "$$" "$!" "$6" > "$READY"
exec /bin/sleep 5
"#,
    )
    .unwrap();
    fs::set_permissions(&recorder, fs::Permissions::from_mode(0o700)).unwrap();
    let ready = dir.path().join("ready");
    let output = dir.path().join("interrupted.svg");
    let pty = native_pty_system().openpty(PtySize::default()).unwrap();
    let original = pty.master.get_termios().unwrap();
    let finished = dir.path().join("finished");
    // Keep a shell as the controlling-terminal owner, as in an interactive invocation.
    let mut command = CommandBuilder::new("/bin/sh");
    command.args(["-c", r#""$TERMFRAME" --config - --record -o "$OUTPUT"; printf '%s' "$?" > "$FINISHED"; exec /bin/sleep 5"#]);
    crate::support::termframe::isolate_environment(|name, value| match value {
        Some(value) => command.env(name, value),
        None => command.env_remove(name),
    });
    command.env("TERMFRAME", env!("CARGO_BIN_EXE_termframe"));
    command.env("OUTPUT", &output);
    command.env("FINISHED", &finished);
    command.env("PATH", format!("{}:/bin:/usr/bin", dir.path().display()));
    command.env("READY", &ready);
    let child = pty.slave.spawn_command(command).unwrap();
    let session = scopeguard::guard((pty, child), |(pty, mut child)| {
        drop(pty);
        let _ = child.kill();
        let _ = child.wait();
    });

    let deadline = Instant::now() + Duration::from_secs(3);
    let (parent, recorder, descendant, pipe) = loop {
        if let Ok(info) = fs::read_to_string(&ready)
            && info.ends_with('\n')
            && let [parent, recorder, descendant, pipe] =
                info.lines().collect::<Vec<_>>().as_slice()
        {
            break (
                Pid::from_raw(parent.parse().unwrap()),
                Pid::from_raw(recorder.parse().unwrap()),
                Pid::from_raw(descendant.parse().unwrap()),
                std::path::PathBuf::from(pipe),
            );
        }
        assert!(Instant::now() < deadline, "recorder never entered raw mode");
        thread::sleep(Duration::from_millis(10));
    };
    let stop_processes = scopeguard::guard([parent, recorder, descendant], |pids| {
        for pid in pids {
            let _ = kill(pid, Signal::SIGKILL);
        }
    });
    assert_ne!(session.0.master.get_termios().unwrap(), original);
    kill(parent, Signal::SIGTERM).unwrap();
    // A repeated signal during the recorder's grace period must not skip cleanup.
    thread::sleep(Duration::from_millis(100));
    kill(parent, Signal::SIGTERM).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let status = loop {
        if let Ok(status) = fs::read_to_string(&finished)
            && !status.is_empty()
        {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "a live FIFO writer blocked cancellation"
        );
        thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(status, "143");
    assert_eq!(kill(recorder, None), Err(Errno::ESRCH));
    assert!(
        kill(descendant, None).is_ok(),
        "writer stopped before the check"
    );
    let restored = session.0.master.get_termios().unwrap();
    // BSD can add PENDIN when canonical mode is re-enabled; every other flag must match.
    let added_pendin = nix::libc::PENDIN & !original.local_flags.bits();
    assert_eq!(
        restored.local_flags.bits() & !added_pendin,
        original.local_flags.bits()
    );
    assert_eq!(restored.input_flags, original.input_flags);
    assert_eq!(restored.output_flags, original.output_flags);
    assert_eq!(restored.control_flags, original.control_flags);
    assert_eq!(restored.control_chars, original.control_chars);
    assert!(!pipe.exists());
    assert!(!output.exists());
    drop(stop_processes);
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
