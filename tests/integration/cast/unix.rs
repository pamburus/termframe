//! Animated SVG coverage that needs Unix: named pipes and live recording.

use std::{fs, path::Path};

use super::{FIXTURE, cast_command, command, plain_names};
use crate::support::termframe::repo_file;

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
    .recording()
    .run();
    let status = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{status}");
    let svg = plain_names(&String::from_utf8(output.stdout).unwrap());
    assert!(svg.starts_with("<?xml "));
    assert!(status.contains("::: Started termframe recording session with asciinema"));
    assert!(status.contains("::: SVG output: stdout"));
    assert!(status.contains("::: The SVG will be rendered when the command exits"));
    let (_, after_session) = status
        .split_once("::: Ended termframe recording session with asciinema")
        .unwrap_or_else(|| panic!("{status}"));
    assert!(
        after_session.contains("::: SVG written to stdout"),
        "{status}"
    );
    assert!(!status.contains("recording.cast"));
    assert!(svg.contains("hello"));
    assert!(svg.contains("world"));
    assert!(svg.contains("<g class=\"crossfade\">"));
    assert!(!svg.contains("ignored padding"));
}

#[test]
fn record_announces_session_end_before_opening_blocked_svg_output() {
    use std::{
        io::{self, Read},
        os::unix::fs::{OpenOptionsExt, PermissionsExt},
    };

    let dir = tempfile::tempdir().unwrap();
    let recorder = dir.path().join("asciinema");
    fs::write(
        &recorder,
        format!(
            "#!/bin/sh\nprintf '%s\\n%s\\n' '{RECORDED_HEADER}' '[0,\"o\",\"hello\"]' > \"$6\"\n"
        ),
    )
    .unwrap();
    fs::set_permissions(&recorder, fs::Permissions::from_mode(0o700)).unwrap();
    let fifo = dir.path().join("output.svg");
    nix::unistd::mkfifo(&fifo, nix::sys::stat::Mode::S_IRWXU).unwrap();
    let log = dir.path().join("stderr");
    let mut reader = None;
    let mut svg = Vec::new();
    let mut drain = |reader: &mut fs::File| {
        if let Err(error) = reader.read_to_end(&mut svg) {
            assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
        }
    };
    let result = command(&["--record", "-o", fifo.to_str().unwrap()])
        .env("PATH", dir.path())
        .recording()
        .stderr(fs::File::create(&log).unwrap())
        .run_with(|_| {
            if reader.is_none()
                && fs::read_to_string(&log)
                    .unwrap()
                    .contains("::: Ended termframe recording session with asciinema")
            {
                // Open both ends so the test can drain available bytes without a
                // blocking open or a reader thread that could outlive the child.
                reader = Some(
                    fs::OpenOptions::new()
                        .read(true)
                        .write(true)
                        .custom_flags(nix::libc::O_NONBLOCK)
                        .open(&fifo)
                        .unwrap(),
                );
            }
            if let Some(reader) = &mut reader {
                drain(reader);
            }
        });

    let status = fs::read_to_string(log).unwrap();
    assert!(result.status.success(), "{status}");
    drain(&mut reader.unwrap());
    assert!(String::from_utf8(svg).unwrap().contains("hello"));
    assert!(status.contains(&format!("::: SVG written to {}", fifo.display())));
}

const RECORDED_HEADER: &str = r#"{"version":3,"term":{"cols":20,"rows":3}}"#;

/// Records a cast with `header` and one output event using a fake asciinema that runs
/// `after` once the cast is written, and writes the SVG to a directory that doesn't exist.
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
        .recording()
        .run();
    assert!(!result.status.success());
    (dir, result)
}

/// The temporary directory of the recordings that [`record_to_unwritable_output`] makes.
/// Its name has a space and a line break, so the printed command must quote the path for a shell
/// and print it as is.
const SAVED_RECORDING_DIR: &str = "tmp dir\nnext line";

/// Returns the recording that termframe reports to have saved in the test's temporary directory.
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

#[test]
fn record_saves_the_session_when_the_svg_cannot_be_written() {
    let (dir, result) = record_to_unwritable_output(RECORDED_HEADER, "");
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains("::: Ended termframe recording session with asciinema"));
    assert!(!error.contains("::: SVG written to"));
    let saved = saved_recording(dir.path(), &error);
    let rendered = cast_command(&saved, &[]).stdout();
    assert!(rendered.contains("kept"));
}

#[test]
fn record_saves_the_session_when_asciinema_fails() {
    let (dir, result) = record_to_unwritable_output(RECORDED_HEADER, "exit 3");
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains("asciinema recording failed"), "{error}");
    saved_recording(dir.path(), &error);
}

#[test]
fn record_saves_the_session_when_its_terminal_is_too_large() {
    let header = r#"{"version":3,"term":{"cols":2001,"rows":1000}}"#;
    let (dir, result) = record_to_unwritable_output(header, "");
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains("maximum supported"), "{error}");
    saved_recording(dir.path(), &error);
}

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
        .recording()
        .run();
    assert!(!result.status.success());
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(!error.contains("the recording was saved"), "{error}");
    assert!(fs::read_dir(&temp).unwrap().next().is_none());
}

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

#[test]
fn record_finishes_when_stderr_is_not_drained() {
    use std::{
        io::Write,
        os::unix::fs::PermissionsExt,
        time::{Duration, Instant},
    };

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
    while stderr.write(&[0]).is_ok() {}
    fcntl(&stderr, FcntlArg::F_SETFL(OFlag::empty())).unwrap();

    let output = dir.path().join("recorded.svg");
    let mut svg_arrived = None;
    let result = command(&["--record", "-o", output.to_str().unwrap()])
        .env("PATH", dir.path())
        // Disable logging so only recording notices write to stderr.
        .env("TERMFRAME_DEBUG_LOG", "off")
        .recording()
        .stderr(stderr)
        .run_with(|_| {
            if output.metadata().is_ok_and(|metadata| metadata.len() > 0) {
                svg_arrived.get_or_insert_with(Instant::now);
            }
        });
    assert!(svg_arrived.is_none_or(|arrival| arrival.elapsed() < Duration::from_millis(1500)));
    assert!(result.status.success(), "{}", result.status);
    assert!(fs::read_to_string(output).unwrap().contains("done"));
}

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
        .recording()
        .run();
    assert!(!result.status.success());
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains(&format!("::: SVG output: {}", output.display())));
    assert!(error.contains(
        "The SVG will be rendered when the session ends; in a shell, press Ctrl+D or type 'exit'"
    ));
    assert!(error.contains("asciinema recording failed"));
    assert!(!output.exists());
}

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
        .recording()
        .run();
    assert!(!result.status.success());
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains("invalid cast header"), "{error}");
    assert_eq!(fs::read_to_string(output).unwrap(), "keep me");
}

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
        .recording()
        .run_with(|parent| {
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
