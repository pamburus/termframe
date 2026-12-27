use crate::support::termframe::Termframe;
use std::fs;

#[test]
fn png_run_rejects_directory_before_capture_and_font_loading() {
    use std::io::{self, BufRead, Read};

    use termframe::{
        appearance::Appearance,
        config::{Settings, mode::Mode, winstyle::WindowStyleConfig},
        output::Output,
        render::png,
        theme::AdaptiveTheme,
    };

    use termframe::app::screenshot::{Options, Request, Source, run_png};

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

#[test]
fn png_replacement_publishes_a_complete_image_and_removes_staging_files() {
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("image.png");
    fs::write(&path, b"original").unwrap();
    #[cfg(unix)]
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    Termframe::new(["-o"]).arg(&path).success();
    tiny_skia::Pixmap::decode_png(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    #[cfg(unix)]
    assert_eq!(
        fs::metadata(path).unwrap().permissions().mode() & 0o777,
        0o640
    );
}

#[cfg(unix)]
#[test]
fn png_rejects_a_symlink_and_preserves_its_target() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("original");
    let path = dir.path().join("image.png");
    fs::write(&target, b"original").unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();
    let error = Termframe::new(["-o"]).arg(&path).error();
    assert!(
        error.contains("PNG destination is not a regular file"),
        "{error}"
    );
    assert_eq!(fs::read_link(path).unwrap(), target);
    assert_eq!(fs::read(target).unwrap(), b"original");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[cfg(unix)]
#[test]
fn png_reports_invalid_filename_before_staging() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("{}.png", "a".repeat(1024)));
    let error = Termframe::new(["-o"]).arg(path).error();
    let expected = std::io::Error::from_raw_os_error(nix::libc::ENAMETOOLONG).to_string();
    assert!(error.contains(&expected), "{error}");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[cfg(windows)]
#[test]
fn png_replacement_leaves_readonly_destination_intact() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("image.png");
    fs::write(&path, b"original").unwrap();
    let original = fs::metadata(&path).unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&path, readonly).unwrap();
    let result = Termframe::new(["-o"]).arg(&path).run();
    let permissions = fs::metadata(&path).unwrap().permissions();
    fs::set_permissions(&path, original).unwrap();
    assert!(!result.status.success());
    assert_eq!(fs::read(path).unwrap(), b"original");
    assert!(permissions.readonly());
}
