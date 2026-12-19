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
