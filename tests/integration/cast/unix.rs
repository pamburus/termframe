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
[ "$7" = "'printf' 'hi there'" ] && [ -p "$8" ] || exit 4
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

#[test]
fn library_recording_preserves_host_sigterm_handling() {
    use std::{
        os::unix::fs::PermissionsExt,
        process::Command,
        sync::{
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
        time::{Duration, Instant},
    };

    use nix::sys::signal::{SaFlags, SigAction, SigHandler, SigSet, Signal, raise, sigaction};

    static RECEIVED: AtomicBool = AtomicBool::new(false);
    extern "C" fn host_handler(_: std::ffi::c_int) {
        RECEIVED.store(true, Ordering::SeqCst);
    }

    fn assert_host_handler() {
        let mut action = std::mem::MaybeUninit::<nix::libc::sigaction>::uninit();
        // A null new action queries the existing disposition without modifying it.
        let handler = unsafe {
            assert_eq!(
                nix::libc::sigaction(nix::libc::SIGTERM, std::ptr::null(), action.as_mut_ptr()),
                0
            );
            action.assume_init().sa_sigaction
        };
        assert_eq!(handler, host_handler as *const () as usize);
    }

    const CHILD: &str = "TERMFRAME_TEST_LIBRARY_RECORDING_CHILD";
    if let Some(ack) = std::env::var_os(CHILD) {
        let action = SigAction::new(
            SigHandler::Handler(host_handler),
            SaFlags::SA_RESTART,
            SigSet::empty(),
        );
        // The subprocess isolates the process-wide handler. It only sets an atomic flag.
        unsafe { sigaction(Signal::SIGTERM, &action) }.unwrap();
        let (sent, received) = mpsc::channel();
        let recorded = termframe::cast::record(None, {
            let ack = ack.clone();
            move || {
                assert_host_handler();
                raise(Signal::SIGTERM).unwrap();
                sent.send(RECEIVED.swap(false, Ordering::SeqCst)).unwrap();
                fs::write(ack, "").unwrap();
            }
        })
        .unwrap();
        assert!(received.recv_timeout(Duration::from_secs(2)).unwrap());
        assert!(recorded.recording.is_ok());
        assert_host_handler();
        raise(Signal::SIGTERM).unwrap();
        assert!(RECEIVED.load(Ordering::SeqCst));
        use termframe::{
            animate::{self, Appearance, LiveRecorder, Notices, Request, Source},
            config::{Settings, mode::Mode, winstyle::WindowStyleConfig},
            output::Output,
            render::{FontMetrics, FontOptions},
            theme::AdaptiveTheme,
        };

        RECEIVED.store(false, Ordering::SeqCst);
        let svg = Path::new(&ack).with_extension("svg");
        let mode = Mode::Dark;
        let request = || Request {
            source: Source::Record {
                command: Some("printf 'two words'".into()),
            },
            output: Output::File(svg.clone()),
            title: None,
            start_at: 0.0,
        };
        let mut settings = Settings::default();
        settings.window.enabled = true;
        let options = || animate::Options {
            appearance: Appearance {
                drawing: (&settings).into(),
                theme: AdaptiveTheme::default().resolve(mode),
                window: WindowStyleConfig::default().window,
                mode,
            },
            env: &settings.env,
            timing: settings.animation,
        };
        let fonts = |_: &str| {
            Ok(FontOptions {
                family: vec!["monospace".into()],
                size: 12.0,
                metrics: FontMetrics {
                    width: 7.2,
                    ascender: 9.6,
                    descender: -2.4,
                },
                faces: Vec::new(),
                weights: Default::default(),
            })
        };
        let (send_notice, receive_notice) = mpsc::channel::<String>();
        let notices = Notices::write(move |message| {
            let _ = send_notice.send(message.to_owned());
        });
        let invalid = animate::run_redirected_cast(request(), options(), fonts, || &[][..], None)
            .unwrap_err();
        assert_eq!(invalid.to_string(), "expected a redirected cast request");

        let mut collision = request();
        collision.source = Source::Cast(animate::Input::Stdin);
        let fixture = repo_file(FIXTURE);
        collision.output = Output::File(fixture.clone());
        let error = animate::run_redirected_cast::<&[u8]>(
            collision,
            options(),
            fonts,
            || panic!("reader acquired before output preflight"),
            Some(same_file::Handle::from_path(fixture).unwrap()),
        )
        .unwrap_err();
        assert!(error.to_string().contains("is the cast being rendered"));

        let mut stdin_request = request();
        stdin_request.source = Source::Cast(animate::Input::Stdin);
        let empty = animate::run(stdin_request, options(), fonts, Notices::Ignore).unwrap_err();
        assert!(format!("{empty:#?}").contains("empty cast file"));
        assert!(!svg.exists());

        animate::run(request(), options(), fonts, notices.clone()).unwrap();
        assert_host_handler();
        assert!(RECEIVED.load(Ordering::SeqCst));
        assert!(fs::read_to_string(&svg).unwrap().contains("<svg"));
        let unnamed_svg = svg.with_extension("unnamed.svg");
        for (backend, notices) in [
            (None, notices.clone()),
            (Some("custom-recorder"), notices),
            (Some("quiet-recorder"), Notices::Ignore),
        ] {
            let mut request = request();
            let rendered_path = if backend.is_none() {
                &unnamed_svg
            } else {
                &svg
            };
            if rendered_path == &svg {
                fs::remove_file(rendered_path).unwrap();
            }
            request.output = Output::File(rendered_path.clone());
            let recorder = LiveRecorder::new(
                |encoded, started| {
                    assert_eq!(encoded, Some("printf 'two words'"));
                    started();
                    let header = RECORDED_HEADER.replace("20", "80");
                    let cast = format!("{header}\n[0,\"o\",\"demo\"]\n").into_bytes();
                    let recording = termframe::cast::parse(cast.as_slice());
                    Ok(termframe::cast::Recorded { recording, cast })
                },
                notices,
            );
            let recorder = match backend {
                Some(name) => recorder.with_backend(name),
                None => recorder,
            };
            animate::run_with_recorder(request, options(), fonts, recorder).unwrap();
            let rendered = fs::read_to_string(rendered_path).unwrap();
            let document = roxmltree::Document::parse(&rendered).unwrap();
            assert!(document.descendants().any(|node| {
                node.has_tag_name("text") && node.text() == Some("printf 'two words'")
            }));
        }
        let start_notice = |backend, path: &Path| {
            format!(
                "::: Started termframe recording session{backend}\n::: SVG output: {}\n::: The SVG will be rendered when the command exits",
                path.display()
            )
        };
        let expected = [
            start_notice(" with asciinema", &svg),
            "::: Ended termframe recording session with asciinema".into(),
            start_notice("", &unnamed_svg),
            format!("::: SVG written to {}", unnamed_svg.display()),
            "::: Ended termframe recording session".into(),
            start_notice(" with custom-recorder", &svg),
            "::: Ended termframe recording session with custom-recorder".into(),
        ];
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut messages = std::collections::HashSet::new();
        while !expected.iter().all(|notice| messages.contains(notice)) {
            let message = receive_notice
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("missing recording notices");
            messages.insert(message);
        }
        return;
    }

    // A subprocess isolates the signal disposition from the other tests.
    let dir = tempfile::tempdir().unwrap();
    let recorder = dir.path().join("asciinema");
    fs::write(
        &recorder,
        format!(
            r#"#!/bin/sh
if [ "$6" = --command ]; then
    kill -TERM "$PPID"
    printf '%s\n%s\n' '{RECORDED_HEADER}' '[0,"o","demo"]' > "$8"
    exit
fi
i=0
while [ "$i" -lt 200 ]; do
    i=$((i+1))
    if [ -f "${CHILD}" ]; then
        printf '%s\n' '{RECORDED_HEADER}' > "$6"
        exit
    fi
    /bin/sleep 0.01
done
exit 1
"#,
        ),
    )
    .unwrap();
    fs::set_permissions(&recorder, fs::Permissions::from_mode(0o700)).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap());
    child
        .args([
            "--exact",
            "cast::unix::library_recording_preserves_host_sigterm_handling",
        ])
        .env(CHILD, dir.path().join("handled"))
        .env("PATH", dir.path());
    let stderr = dir.path().join("handled.stderr");
    let result = crate::support::termframe::Recording::new(child)
        .stderr(fs::File::create(&stderr).unwrap())
        .run();
    let stdout = String::from_utf8_lossy(&result.stdout);
    let stderr = fs::read_to_string(stderr).unwrap();
    assert!(
        result.status.success(),
        "{}: {stdout}\n{stderr}",
        result.status
    );
    assert!(stdout.contains("1 passed"), "{stdout}");
    assert!(
        !stderr.lines().any(|line| line.starts_with("::: ")),
        "unexpected recording notices on library stderr: {stderr}"
    );
}

#[test]
fn library_recording_can_cancel_before_startup() {
    use std::{
        io,
        sync::{atomic::AtomicBool, mpsc},
        time::Duration,
    };

    let (sent, received) = mpsc::channel();

    let result = termframe::cast::record_with_cancellation(
        None,
        move || sent.send(()).unwrap(),
        &AtomicBool::new(true),
    );
    let Err(error) = result else {
        panic!("cancelled recording should fail before startup");
    };
    assert_eq!(
        error.downcast_ref::<io::Error>().unwrap().kind(),
        io::ErrorKind::Interrupted
    );
    assert_eq!(
        received.recv_timeout(Duration::from_secs(2)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    );
}

#[test]
fn library_recording_reports_cancellation_while_running() {
    check_library_recording_cancellation("running");
}

#[test]
fn library_recording_reports_cancellation_while_draining() {
    check_library_recording_cancellation("draining");
}

#[test]
fn library_recording_reports_cancellation_while_draining_after_failure() {
    check_library_recording_cancellation("draining_after_failure");
}

fn check_library_recording_cancellation(phase: &str) {
    use std::{
        io,
        os::unix::fs::PermissionsExt,
        process::Command,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        thread,
        time::{Duration, Instant},
    };

    use nix::{errno::Errno, sys::signal::kill, unistd::Pid};

    const CHILD: &str = "TERMFRAME_TEST_LIBRARY_CANCEL_PHASE";
    if std::env::var_os(CHILD).is_some() {
        assert!(
            fs::File::open("/dev/tty").is_err(),
            "fixture has a controlling terminal"
        );
        let draining = phase != "running";
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancel = cancelled.clone();
        let result = termframe::cast::record_with_cancellation(
            None,
            move || {
                let deadline = Instant::now() + Duration::from_secs(4);
                loop {
                    if let Ok(pid) = fs::read_to_string("recorder.pid")
                        && let Ok(pid) = pid.trim().parse()
                        && (kill(Pid::from_raw(pid), None) == Err(Errno::ESRCH)) == draining
                    {
                        cancel.store(true, Ordering::Relaxed);
                        return;
                    }
                    assert!(
                        Instant::now() < deadline,
                        "recorder did not reach the cancellation point"
                    );
                    thread::sleep(Duration::from_millis(10));
                }
            },
            &cancelled,
        )
        .unwrap();
        if draining {
            fs::write("done", "").unwrap();
            let deadline = Instant::now() + Duration::from_secs(2);
            while !Path::new("writer.closed").exists() {
                assert!(Instant::now() < deadline, "FIFO writer did not close");
                thread::sleep(Duration::from_millis(10));
            }
        }
        let error = result.recording.unwrap_err();
        assert_eq!(
            error.downcast_ref::<io::Error>().unwrap().kind(),
            io::ErrorKind::Interrupted
        );
        let fixture = fs::read("sample.cast").unwrap();
        assert!(fixture.starts_with(&result.cast));
        assert!(result.cast.starts_with(
            format!("{RECORDED_HEADER}\n[0,\"o\",\"demo 0\"]\n[0,\"o\",\"demo 1\"]\n").as_bytes()
        ));
        assert!(fs::read_dir("pipes").unwrap().next().is_none());
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let recorder = dir.path().join("asciinema");
    fs::create_dir(dir.path().join("pipes")).unwrap();
    let mut fixture = format!("{RECORDED_HEADER}\n");
    for index in 0..16384 {
        use std::fmt::Write;
        writeln!(fixture, r#"[0,"o","demo {index}"]"#).unwrap();
    }
    fs::write(dir.path().join("sample.cast"), fixture).unwrap();
    fs::write(
        &recorder,
        r#"#!/bin/sh
exec 3>"$6"
/bin/cat sample.cast >&3
if [ "$TERMFRAME_TEST_LIBRARY_CANCEL_PHASE" = running ]; then
    echo $$ > recorder.pid
    exec /bin/sleep 8
fi
(
    while [ -f sample.cast ] && [ ! -f done ]; do
        /bin/sleep 0.01
    done
    exec 3>&-
    : > writer.closed
) &
echo $$ > recorder.pid
if [ "$TERMFRAME_TEST_LIBRARY_CANCEL_PHASE" = draining_after_failure ]; then
    exit 7
fi
"#,
    )
    .unwrap();
    fs::set_permissions(&recorder, fs::Permissions::from_mode(0o700)).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap());
    child
        .args([
            "--exact",
            &format!("cast::unix::library_recording_reports_cancellation_while_{phase}"),
        ])
        .env(CHILD, phase)
        .env("PATH", dir.path())
        .env("TMPDIR", dir.path().join("pipes"))
        .current_dir(dir.path());
    let result = crate::support::termframe::Recording::new(child).run();
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(result.status.success(), "{}: {stdout}", result.status);
    assert!(stdout.contains("1 passed"), "{stdout}");
}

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
    let open_error = std::io::Error::from_raw_os_error(nix::errno::Errno::ENOENT as i32);
    assert!(
        error
            .lines()
            .any(|line| line.ends_with(&open_error.to_string())),
        "{error}"
    );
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
    check_recorder_shutdown(false, true, false);
}

#[test]
fn forced_recorder_shutdown_leaves_foreground_tty_untouched() {
    check_recorder_shutdown(true, true, false);
}

#[test]
fn forced_recorder_shutdown_restores_non_controlling_stdin_pty() {
    check_recorder_shutdown(false, false, false);
}

#[test]
fn failed_recorder_restores_tty_before_an_inherited_writer_closes() {
    check_recorder_shutdown(false, true, true);
}

fn check_recorder_shutdown(background: bool, controlling_terminal: bool, fail: bool) {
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
if [ "$BACKGROUND" = 0 ]; then
    stty raw -echo || exit 2
fi
exec 3>"$6"
/bin/sleep 5 &
printf '%s\n%s\n%s\n%s\n' "$PPID" "$$" "$!" "$6" > "$READY"
if [ "$FAIL" = 1 ]; then
    while [ ! -f "$FAIL_NOW" ]; do /bin/sleep 0.01; done
    exit 7
fi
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
    let fail_now = dir.path().join("fail");
    // Keep a shell as the controlling-terminal owner, as in an interactive invocation.
    let mut command = CommandBuilder::new("/bin/sh");
    command.set_controlling_tty(controlling_terminal);
    command.args([
        "-c",
        r#"
if [ "$BACKGROUND" = 1 ]; then
    set -m
    "$TERMFRAME" --config - --record -o "$OUTPUT" &
    wait "$!"
else
    "$TERMFRAME" --config - --record -o "$OUTPUT"
fi
printf '%s' "$?" > "$FINISHED"
exec /bin/sleep 5
"#,
    ]);
    command.env("BACKGROUND", if background { "1" } else { "0" });
    crate::support::termframe::isolate_environment(|name, value| match value {
        Some(value) => command.env(name, value),
        None => command.env_remove(name),
    });
    command.env("TERMFRAME", env!("CARGO_BIN_EXE_termframe"));
    command.env("OUTPUT", &output);
    command.env("FINISHED", &finished);
    command.env("PATH", format!("{}:/bin:/usr/bin", dir.path().display()));
    command.env("READY", &ready);
    command.env("FAIL", if fail { "1" } else { "0" });
    command.env("FAIL_NOW", &fail_now);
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
    let before_cancel = session.0.master.get_termios().unwrap();
    if background {
        use nix::unistd::{getpgid, tcgetpgrp};
        use std::os::fd::BorrowedFd;
        let raw_fd = session.0.master.as_raw_fd().unwrap();
        // The PTY session owns the master for the duration of the query.
        let master = unsafe { BorrowedFd::borrow_raw(raw_fd) };
        let foreground = tcgetpgrp(master).unwrap();
        assert_ne!(getpgid(Some(parent)).unwrap(), foreground);
        assert_eq!(before_cancel, original);
    } else {
        assert_ne!(before_cancel, original);
    }
    if fail {
        fs::write(fail_now, "").unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while pipe.exists()
            || session.0.master.get_termios().unwrap().input_flags != original.input_flags
        {
            assert!(
                Instant::now() < deadline,
                "recorder did not restore terminal before draining"
            );
            thread::sleep(Duration::from_millis(10));
        }
        assert!(
            !finished.exists(),
            "recorder did not wait for the remaining writer"
        );
        assert!(
            kill(descendant, None).is_ok(),
            "writer exited before terminal restoration"
        );
        kill(descendant, Signal::SIGKILL).unwrap();
    } else {
        kill(parent, Signal::SIGTERM).unwrap();
        // A repeated signal during the recorder's grace period must not skip cleanup.
        thread::sleep(Duration::from_millis(100));
        kill(parent, Signal::SIGTERM).unwrap();
    }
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
    assert_eq!(status, if fail { "1" } else { "143" });
    assert_eq!(kill(recorder, None), Err(Errno::ESRCH));
    if !fail {
        assert!(
            kill(descendant, None).is_ok(),
            "writer stopped before the check"
        );
    }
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

#[test]
fn record_preserves_argv_with_explicit_title() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("program with spaces");
    let recorder = dir.path().join("asciinema");
    let reserved = dir.path().join("if");
    fs::write(
        &program,
        "#!/bin/sh\nprintf '%s\\000' \"$@\" > \"$CAPTURED\"\n",
    )
    .unwrap();
    let header = RECORDED_HEADER.replace("20", "160");
    fs::write(
        &recorder,
        format!(
            "#!/bin/sh\n[ \"$6\" = --command ] || exit 2\n/bin/sh -c \"$7\" || exit 3\nprintf '%s\\n%s\\n' '{header}' '[0,\"o\",\"recorded\"]' > \"$8\"\n"
        ),
    )
    .unwrap();
    fs::copy(&program, &reserved).unwrap();
    for executable in [&program, &reserved, &recorder] {
        fs::set_permissions(executable, fs::Permissions::from_mode(0o700)).unwrap();
    }

    let args = ["two words", "both'\"quotes", "", "ž", "$HOME; * | >"];
    let program = program.to_str().unwrap();
    for (index, (program, title)) in [
        (program, None),
        (program, Some("Explicit recording title")),
        ("if", None),
    ]
    .into_iter()
    .enumerate()
    {
        let captured = dir.path().join(format!("argv-{index}"));
        let mut cli = vec!["--record", "--window=true"];
        if let Some(title) = title {
            cli.extend(["--title", title]);
        }
        cli.extend(["--", program]);
        cli.extend(args);
        let output = command(&cli)
            .env("PATH", dir.path())
            .env("CAPTURED", &captured)
            .recording()
            .run();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let svg = String::from_utf8(output.stdout).unwrap();
        let expected_title = title
            .map(str::to_owned)
            .unwrap_or_else(|| termframe::command::to_title(Some(program), args).unwrap());
        let document = roxmltree::Document::parse(&svg).unwrap();
        assert!(
            document.descendants().any(|node| {
                node.has_tag_name("text") && node.text() == Some(expected_title.as_str())
            }),
            "{svg}"
        );
        assert_eq!(
            fs::read(&captured).unwrap(),
            (args.join("\0") + "\0").into_bytes()
        );
    }
}

#[test]
fn malformed_cast_never_opens_fifo_destination() {
    let dir = tempfile::tempdir().unwrap();
    let fifo = dir.path().join("output.svg");
    nix::unistd::mkfifo(&fifo, nix::sys::stat::Mode::S_IRWXU).unwrap();
    let cast = dir.path().join("invalid.cast");
    fs::write(&cast, "invalid header\n").unwrap();

    let result = cast_command(&cast, &["-o", fifo.to_str().unwrap()])
        .recording()
        .run();
    assert!(!result.status.success());
    let stderr = String::from_utf8(result.stderr).unwrap();
    assert!(stderr.contains("invalid cast header"), "{stderr}");
}
