use std::io::{self, Write};

use crate::{
    config::{theme, winstyle},
    diagnostics::{AppInfoProvider, UsageRequest, UsageResponse, write_error},
    error::Error,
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
    write_error(&mut buf, &err, &AppWithUsage).unwrap();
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
        saved: "/tmp/my session.cast".into(),
    };
    let cause = std::error::Error::source(&err).unwrap();
    assert_eq!(cause.to_string(), "capturing");
    let mut output = Vec::new();
    write_error(&mut output, &err, &AppWithUsage).unwrap();
    let output = String::from_utf8(output).unwrap();
    assert_eq!(output.matches("capturing: ").count(), 1);
    assert_eq!(
        output.lines().skip(1).collect::<Vec<_>>(),
        [
            format!(
                "{TIP} lower the rate with \u{1b}[1m--fps\u{1b}[0m, start later with \u{1b}[1m--start-at\u{1b}[0m, or use a smaller terminal"
            ),
            format!(
                "{TIP} the recording was saved to /tmp/my session.cast; use \u{1b}[1m--cast\u{1b}[0m '/tmp/my session.cast' to render it again"
            ),
        ]
    );
}

#[test]
fn test_log() {
    let err = Error::Io(std::io::Error::other("test"));
    let mut buf = Vec::new();
    write_error(&mut buf, &err, &TestAppInfo).unwrap();
    assert_eq!(
        String::from_utf8(buf).unwrap(),
        "\u{1b}[1m\u{1b}[91merror:\u{1b}[39m\u{1b}[0m test\n"
    );
}

#[test]
fn test_error_log() {
    let err = std::io::Error::other("test error");
    let mut buffer = Vec::new();
    let _ = write_error(&mut buffer, &Error::Io(err), &TestAppInfo);

    let log_output = String::from_utf8(buffer).unwrap();
    println!("Error log output: {}", log_output);

    assert!(log_output.contains("test error"));
}

#[test]
fn writes_name_suggestions() {
    let theme = theme::Error::ThemeNotFound {
        name: "example".into(),
        suggestions: Suggestions::new("example", ["example", "examples"]),
    };
    assert_eq!(
        tips(theme.into())[0],
        format!("{TIP} did you mean \x1b[33m\"example\"\x1b[0m or \x1b[33m\"examples\"\x1b[0m?")
    );

    let style = winstyle::Error::WindowStyleNotFound {
        name: "rectangle".into(),
        suggestions: Suggestions::new("rectangle", ["rectangles"]),
    };
    assert_eq!(
        tips(style.into())[0],
        format!("{TIP} did you mean \x1b[33m\"rectangles\"\x1b[0m?")
    );
}

#[test]
fn returns_the_writer_error() {
    struct BrokenWriter;

    impl Write for BrokenWriter {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let result = write_error(&mut BrokenWriter, &theme_not_found(), &AppWithUsage);
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::BrokenPipe);
}

#[test]
fn omits_usage_when_the_provider_has_no_suggestion() {
    let mut output = Vec::new();
    write_error(&mut output, &theme_not_found(), &TestAppInfo).unwrap();
    let output = String::from_utf8(output).unwrap();
    assert_eq!(output.lines().count(), 1);
    assert!(output.contains("no-such-theme"));
}
