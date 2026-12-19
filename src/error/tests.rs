use std::io::{self, Write};

use crate::{
    config::{theme, winstyle},
    error::{AppInfoProvider, Error, UsageRequest, UsageResponse},
    xerr::Suggestions,
};

struct TestAppInfo;
impl AppInfoProvider for TestAppInfo {}

struct AppWithUsage;

impl AppInfoProvider for AppWithUsage {
    fn usage_suggestion(&self, request: UsageRequest) -> Option<UsageResponse> {
        crate::cli::usage(request)
    }
}

/// Returns the tip lines that follow the error line.
fn tips(err: Error) -> Vec<String> {
    let mut buf = Vec::new();
    err.log_to(&mut buf, &AppWithUsage).unwrap();
    let output = String::from_utf8(buf).unwrap();
    output.lines().skip(1).map(String::from).collect()
}

fn theme_not_found() -> Error {
    theme::Error::ThemeNotFound {
        name: "no-such-theme".into(),
        suggestions: Suggestions::none(),
    }
    .into()
}

fn window_style_not_found() -> Error {
    winstyle::Error::WindowStyleNotFound {
        name: "no-such-style".into(),
        suggestions: Suggestions::none(),
    }
    .into()
}

const TIP: &str = "\u{1b}[1m\u{1b}[32m  tip:\u{1b}[39m\u{1b}[0m";

#[test]
fn test_usage_tip_names_only_the_option() {
    assert_eq!(
        tips(theme_not_found()),
        [format!(
            "{TIP} use \u{1b}[1m--list-themes\u{1b}[0m to list available themes"
        )]
    );
    assert_eq!(
        tips(window_style_not_found()),
        [format!(
            "{TIP} use \u{1b}[1m--list-window-styles\u{1b}[0m to list available window styles"
        )]
    );
}

#[test]
fn test_recording_not_rendered_names_the_problem_and_the_saved_file() {
    let err = Error::RecordingNotRendered {
        error: Box::new(Error::Io(io::Error::other("cannot write"))),
        saved: "/tmp/session.cast".into(),
    };
    assert_eq!(
        err.to_string(),
        "recording could not be rendered: cannot write"
    );
    assert_eq!(
        tips(err),
        [format!(
            "{TIP} the recording was saved to /tmp/session.cast; use \u{1b}[1m--cast\u{1b}[0m /tmp/session.cast to render it again"
        )]
    );
}

#[test]
fn test_recording_not_rendered_keeps_the_tips_of_its_error() {
    let err = Error::RecordingNotRendered {
        error: Box::new(Error::Other(
            anyhow::Error::from(crate::animation::Error::TooManyFrames).context("capturing"),
        )),
        saved: "/tmp/session.cast".into(),
    };
    assert_eq!(
        tips(err),
        [
            format!(
                "{TIP} lower the rate with \u{1b}[1m--fps\u{1b}[0m, start later with \u{1b}[1m--start-at\u{1b}[0m, or use a smaller terminal"
            ),
            format!(
                "{TIP} the recording was saved to /tmp/session.cast; use \u{1b}[1m--cast\u{1b}[0m /tmp/session.cast to render it again"
            ),
        ]
    );
}

#[test]
fn test_log() {
    let err = Error::Io(std::io::Error::other("test"));
    let mut buf = Vec::new();
    err.log_to(&mut buf, &TestAppInfo).unwrap();
    assert_eq!(
        String::from_utf8(buf).unwrap(),
        "\u{1b}[1m\u{1b}[91merror:\u{1b}[39m\u{1b}[0m test\n"
    );
}

#[test]
fn test_formatter() {
    let mut output = Vec::new();

    struct MockFormatter<W: Write> {
        output: W,
    }

    impl<W: Write> MockFormatter<W> {
        fn new(output: W) -> Self {
            Self { output }
        }

        fn format_grouped_list<I, G, S>(&mut self, groups: I) -> io::Result<()>
        where
            I: IntoIterator<Item = (G, S)>,
            G: AsRef<str>,
            S: IntoIterator,
            S::Item: AsRef<str>,
        {
            for (group, items) in groups {
                writeln!(self.output, "# {}", group.as_ref())?;
                for item in items {
                    writeln!(self.output, "- {}", item.as_ref())?;
                }
            }
            Ok(())
        }
    }

    let mut formatter = MockFormatter::new(&mut output);

    let groups = vec![
        ("Group1", vec!["Item1", "Item2", "Item3"]),
        ("Group2", vec!["ItemA", "ItemB"]),
    ];

    formatter.format_grouped_list(groups).unwrap();

    let output = String::from_utf8(output).unwrap();
    println!("Formatted output: {}", output);

    assert!(output.contains("Group1"));
    assert!(output.contains("Item1"));
    assert!(output.contains("Item2"));
    assert!(output.contains("Item3"));
    assert!(output.contains("Group2"));
    assert!(output.contains("ItemA"));
    assert!(output.contains("ItemB"));
}

#[test]
fn test_error_log() {
    let err = std::io::Error::other("test error");
    let mut buffer = Vec::new();
    let _ = Error::Io(err).log_to(&mut buffer, &TestAppInfo);

    let log_output = String::from_utf8(buffer).unwrap();
    println!("Error log output: {}", log_output);

    assert!(log_output.contains("test error"));
}
