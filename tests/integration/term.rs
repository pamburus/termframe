//! Running commands in the terminal of the library.

// Commands that report their directory need Unix.
#[cfg(unix)]
mod unix;

#[cfg(windows)]
#[test]
fn windows_child_can_exit_with_code_259_before_the_deadline() {
    use portable_pty::CommandBuilder;
    use std::time::{Duration, Instant};
    use termframe::term::{Options, Terminal};

    let mut terminal = Terminal::new(Options::default());
    let mut command = CommandBuilder::new("cmd.exe");
    command.args(["/D", "/C", "echo ready & exit 259"]);
    // Allow the session to clean up even if polling mistakes 259 for STILL_ACTIVE.
    let started = Instant::now();
    terminal
        .run(command, Some(Duration::from_secs(20)))
        .unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "exit code 259 was treated as STILL_ACTIVE"
    );
    let screen = terminal.surface().screen_chars_to_string();
    assert!(screen.contains("ready"), "{screen:?}");
}
