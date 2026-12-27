// std imports
use std::{collections::HashMap, time::Duration};

// third-party imports
use portable_pty::CommandBuilder;

// local imports
use termframe::term::{Options, Terminal};

#[test]
fn command_runs_in_the_directory_it_was_given() {
    let mut terminal = Terminal::new(Options {
        cols: Some(20),
        rows: Some(3),
        background: None,
        foreground: None,
        env: HashMap::new(),
    });
    let mut command = CommandBuilder::new("pwd");
    command.cwd("/");
    terminal
        .run(command, Some(Duration::from_secs(10)))
        .unwrap();
    let screen = terminal.surface().screen_chars_to_string();
    assert_eq!(screen.lines().next().unwrap().trim_end(), "/", "{screen}");
}

#[test]
fn command_receives_size_environment_and_terminal_response() {
    let mut terminal = Terminal::new(Options {
        env: HashMap::from([("TERMFRAME_SESSION_TEST".into(), "session-value".into())]),
        ..Options::default()
    });
    terminal.set_width(40);
    terminal.set_height(5);
    let mut command = CommandBuilder::new("sh");
    command.args([
        "-c",
        r#"stty raw -echo || exit 1
printf '\033[6n'
reply=$(dd bs=1 count=6 2>/dev/null)
[ "$reply" = "$(printf '\033[1;1R')" ] || exit 1
printf '%s %s\r\n' "$TERMFRAME_SESSION_TEST" "$(stty size)""#,
    ]);
    terminal.run(command, Some(Duration::from_secs(5))).unwrap();
    let screen = terminal.surface().screen_chars_to_string();
    assert!(screen.contains("session-value 5 40"), "{screen:?}");
}

#[test]
fn failed_spawn_returns_an_error() {
    let mut terminal = Terminal::new(Options::default());
    terminal
        .run(
            CommandBuilder::new("/nonexistent/termframe-session-test"),
            Some(Duration::from_secs(5)),
        )
        .unwrap_err();
}

#[test]
fn timeout_stops_a_sleeping_child() {
    let mut terminal = Terminal::new(Options::default());
    let mut command = CommandBuilder::new("sh");
    command.args([
        "-c",
        "printf ready; sleep 2 </dev/null >/dev/null 2>&1; printf finished",
    ]);
    terminal.run(command, Some(Duration::from_secs(1))).unwrap();
    let screen = terminal.surface().screen_chars_to_string();
    assert!(screen.contains("ready"), "{screen:?}");
    assert!(!screen.contains("finished"), "{screen:?}");
}

#[test]
fn command_uses_requested_size_after_replay_restores_the_primary_screen() {
    let mut terminal = Terminal::new(Options {
        cols: Some(20),
        rows: Some(3),
        ..Options::default()
    });
    terminal
        .replay(
            ["\x1b[?1049h"].into_iter(),
            |_| None::<()>,
            |_, _, _, _| Ok(()),
        )
        .unwrap();
    terminal.set_width(40);
    terminal.set_height(5);
    terminal
        .replay(
            ["\x1b[?1049l"].into_iter(),
            |_| None::<()>,
            |_, _, _, _| Ok(()),
        )
        .unwrap();
    assert_eq!(terminal.surface().dimensions(), (20, 3));

    let mut command = CommandBuilder::new("sh");
    command.args(["-c", "stty size"]);
    terminal.run(command, Some(Duration::from_secs(5))).unwrap();
    let screen = terminal.surface().screen_chars_to_string();
    assert!(screen.contains("5 40"), "{screen:?}");
}

#[test]
fn capture_finishes_while_a_descendant_holds_the_pty_open() {
    let directory = tempfile::tempdir().unwrap();
    let ready = directory.path().join("holder-ready");
    let release = directory.path().join("release-holder");
    let released = directory.path().join("holder-released");
    let (finished, result) = std::sync::mpsc::channel();
    let worker = std::thread::spawn({
        let ready = ready.clone();
        let release = release.clone();
        let released = released.clone();
        move || {
            let mut terminal = Terminal::new(Options::default());
            let mut command = CommandBuilder::new("sh");
            command.set_controlling_tty(false);
            command.args([
                "-c",
                r#"trap '' HUP
(
    test -t 1 || exit 1
    : > "$1"
    for i in 1 2 3 4 5 6 7 8; do
        test -e "$2" && break
        sleep 1
    done
    : > "$3"
) &
for i in 1 2 3 4; do
    if test -e "$1"; then
        printf 'final output\n'
        exit 0
    fi
    sleep 0.1
done
exit 1"#,
                "sh",
            ]);
            command.arg(ready);
            command.arg(release);
            command.arg(released);
            let outcome = terminal
                .run(command, None)
                .map(|()| terminal.surface().screen_chars_to_string());
            let _ = finished.send(outcome);
        }
    });
    let outcome = result.recv_timeout(Duration::from_secs(4));
    let held_at_return = !released.exists();
    std::fs::write(&release, []).unwrap();
    let outcome = outcome.expect("capture waited for the descendant");
    worker.join().unwrap();
    assert!(ready.exists(), "descendant did not inherit the slave");
    let screen = outcome.unwrap();
    assert!(held_at_return, "descendant stopped before capture returned");
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while !released.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(released.exists(), "descendant did not acknowledge release");
    assert!(screen.contains("final output"), "{screen:?}");
}

#[test]
fn response_writer_resumes_after_a_full_input_queue() {
    let mut terminal = Terminal::new(Options::default());
    let mut command = CommandBuilder::new("sh");
    // Send more cursor queries than the raw input queue can hold replies
    // for, then consume all six bytes of each reply before exiting.
    command.args([
        "-c",
        r#"stty raw -echo || exit 1
awk 'BEGIN { for (i = 0; i < 8192; i++) printf "\033[6n" }'
[ "$(head -c 49152 | wc -c)" -eq 49152 ] && printf done"#,
    ]);
    terminal
        .run(command, Some(Duration::from_secs(10)))
        .unwrap();
    assert!(terminal.surface().screen_chars_to_string().contains("done"));
}
