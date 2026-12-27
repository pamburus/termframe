use super::initial_size;

#[test]
fn initial_size_uses_request_preferences_and_constraints() {
    for (spec, fallback, expected) in [
        ("80", 240, 80),
        ("24@30", 1024, 24),
        ("auto", 240, 240),
        ("auto", 1024, 1024),
        ("80..120", 240, 80),
        ("..40", 1024, 40),
        ("80..120:4@85", 240, 88),
        ("..40@60", 1024, 40),
        ("@32", 1024, 32),
    ] {
        assert_eq!(
            initial_size(spec.parse().unwrap(), fallback),
            expected,
            "{spec}"
        );
    }
}

#[test]
fn redirected_capture_uses_request_size_with_conflicting_settings() {
    use crate::{
        config::{Settings, mode::Mode, winstyle::WindowStyleConfig},
        theme::AdaptiveTheme,
    };

    use super::{Appearance, Options, Output, Request, Source, run};

    let mut settings = Settings::default();
    settings.terminal.width = 40.into();
    settings.terminal.height = 30.into();
    // Both positions clamp to the same cell on the requested 8x4 surface.
    let mut input = &b"\x1b[4;8HA\x1b[30;40HB"[..];
    let mut captured = String::new();
    let result = run(
        Request {
            source: Source::Redirected(&mut input),
            width: 8.into(),
            height: 4.into(),
            title: None,
            output: Output::Stdout,
        },
        Options {
            appearance: Appearance {
                drawing: (&settings).into(),
                theme: AdaptiveTheme::default().resolve(Mode::Dark),
                window: WindowStyleConfig::default().window,
                mode: Mode::Dark,
            },
            env: settings.env,
            syntax: settings.syntax,
        },
        |content, _| {
            captured.push_str(content);
            Err(anyhow::anyhow!("stop before rendering").into())
        },
    );

    assert_eq!(result.unwrap_err().to_string(), "stop before rendering");
    assert_eq!(captured.trim(), "B");
}

#[test]
fn failed_write_or_changed_destination_prevents_publication() {
    use std::{cell::Cell, io::ErrorKind};

    for failure in [ErrorKind::WriteZero, ErrorKind::InvalidInput] {
        let staged = Cell::new(false);
        let mut buffer = [0; 3];
        let capacity = if failure == ErrorKind::WriteZero {
            2
        } else {
            3
        };
        let mut checks = 0;
        let error = super::publish_png(
            || {
                checks += 1;
                if staged.get() {
                    return Err(ErrorKind::InvalidInput.into());
                }
                Ok(None)
            },
            || {
                staged.set(true);
                Ok((&mut buffer[..capacity], ()))
            },
            b"PNG",
            |_, _| panic!("published after a failure"),
        )
        .unwrap_err();
        assert_eq!(error.kind(), failure);
        assert_eq!(&buffer[..capacity], &b"PNG"[..capacity]);
        assert_eq!(
            checks,
            if failure == ErrorKind::WriteZero {
                1
            } else {
                2
            }
        );
    }
}
