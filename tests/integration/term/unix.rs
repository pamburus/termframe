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
