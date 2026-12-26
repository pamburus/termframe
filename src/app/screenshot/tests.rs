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
fn failed_png_write_preserves_existing_output() {
    use std::{
        fs,
        io::{self, Write},
    };

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("capture.png");
    fs::write(&path, b"original").unwrap();
    let error = super::write_png(&path, |file| {
        file.write_all(b"partial PNG")?;
        Err(io::Error::other("injected write failure"))
    })
    .unwrap_err();
    assert_eq!(error.to_string(), "injected write failure");
    assert_eq!(fs::read(&path).unwrap(), b"original");
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[test]
fn png_write_replaces_an_existing_regular_file() {
    use std::{fs, io::Write};

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("capture.png");
    fs::write(&path, b"original").unwrap();
    super::write_png(&path, |file| {
        file.write_all(b"partial ")?;
        assert_eq!(fs::read(&path)?, b"original");
        file.write_all(b"replacement")
    })
    .unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"partial replacement");
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn png_write_preserves_existing_symlink() {
    use std::{
        fs,
        io::{self, Write},
        os::unix::fs::symlink,
    };

    let directory = tempfile::tempdir().unwrap();
    let target = directory.path().join("original.png");
    let output = directory.path().join("capture.png");
    fs::write(&target, b"original").unwrap();
    symlink(&target, &output).unwrap();
    let error = super::write_png(&output, |file| file.write_all(b"replacement")).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(fs::read_link(&output).unwrap(), target);
    assert_eq!(fs::read(&target).unwrap(), b"original");
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 2);
}

#[cfg(unix)]
#[test]
fn png_write_rechecks_the_destination_after_staging() {
    use std::{
        fs,
        io::{self, Write},
        os::unix::fs::symlink,
    };

    let directory = tempfile::tempdir().unwrap();
    let target = directory.path().join("target.png");
    let output = directory.path().join("capture.png");
    fs::write(&target, b"target").unwrap();
    fs::write(&output, b"original").unwrap();
    let error = super::write_png(&output, |file| {
        file.write_all(b"staged")?;
        fs::remove_file(&output)?;
        symlink(&target, &output)
    })
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(fs::read_link(&output).unwrap(), target);
    assert_eq!(fs::read(&target).unwrap(), b"target");
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 2);
}

#[cfg(unix)]
#[test]
fn png_write_reports_destination_metadata_error_before_staging() {
    use std::{fs, io};

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("a".repeat(1024));
    let error = super::write_png(&path, |_| panic!("invalid filename accepted")).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidFilename);
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[test]
fn png_run_rejects_directory_before_capture_and_font_loading() {
    use std::io::{self, BufRead, Read};

    use crate::{
        config::{Settings, mode::Mode, winstyle::WindowStyleConfig},
        render::png,
        theme::AdaptiveTheme,
    };

    use super::{Appearance, Options, Output, Request, Source, run_png};

    struct Unreadable;
    impl Read for Unreadable {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            panic!("PNG request consumed input before validating the destination");
        }
    }
    impl BufRead for Unreadable {
        fn fill_buf(&mut self) -> io::Result<&[u8]> {
            panic!("PNG request consumed input before validating the destination");
        }
        fn consume(&mut self, _: usize) {
            panic!("PNG request consumed input before validating the destination");
        }
    }

    let directory = tempfile::tempdir().unwrap();
    let invalid = directory.path().join("not-a-file.png");
    std::fs::create_dir(&invalid).unwrap();
    let settings = Settings::default();
    let error = run_png(
        Request {
            source: Source::Redirected(&mut Unreadable),
            width: 1.into(),
            height: 1.into(),
            title: None,
            output: Output::File(invalid),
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
        |_, _| panic!("PNG request loaded fonts before validating the destination"),
        png::Options::new(1.0, 72.0).unwrap(),
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("PNG destination is not a regular file"),
        "{error}"
    );
}

#[cfg(unix)]
#[test]
fn png_replacement_keeps_destination_mode() {
    use std::{fs, io::Write, os::unix::fs::PermissionsExt};

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("capture.png");
    fs::write(&path, b"original").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    super::write_png(&path, |file| file.write_all(b"replacement")).unwrap();

    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o640
    );
}

#[cfg(windows)]
#[test]
fn png_replacement_leaves_readonly_destination_intact() {
    use std::{fs, io::Write};

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("capture.png");
    fs::write(&path, b"original").unwrap();
    let original_permissions = fs::metadata(&path).unwrap().permissions();
    let mut readonly_permissions = original_permissions.clone();
    readonly_permissions.set_readonly(true);
    fs::set_permissions(&path, readonly_permissions).unwrap();

    let result = super::write_png(&path, |file| file.write_all(b"replacement"));
    let permissions = fs::metadata(&path).unwrap().permissions();
    fs::set_permissions(&path, original_permissions).unwrap();

    assert!(result.is_err());
    assert_eq!(fs::read(path).unwrap(), b"original");
    assert!(permissions.readonly());
}
