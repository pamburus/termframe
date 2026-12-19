use crate::support::termframe::Termframe;

#[test]
fn help_shows_usage() {
    let output = Termframe::new(["--help"]).stdout();
    assert!(output.contains("Usage:"), "{output}");
    assert!(output.contains("--list-themes"), "{output}");
}

#[test]
fn shell_completions_are_printed() {
    let output = Termframe::new(["--shell-completions", "zsh"]).stdout();
    assert!(output.starts_with("#compdef termframe"), "{output}");
}

#[test]
fn man_page_is_printed() {
    let output = Termframe::new(["--man-page"]).stdout();
    assert!(output.contains(".TH termframe 1"), "{output}");
}

#[cfg(unix)]
#[test]
fn no_source_with_interactive_stdin_shows_help() {
    let output = Termframe::new(std::iter::empty::<&str>()).interactive_stdout();
    assert_eq!(output, Termframe::new(["--help"]).stdout());
}
