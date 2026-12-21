use super::*;

#[test]
fn writing_svg_retries_short_writes_and_reports_output_errors() {
    #[derive(Default)]
    struct Writer {
        bytes: Vec<u8>,
        fail_write: bool,
        fail_flush: bool,
        flushed: bool,
    }

    impl Write for Writer {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.fail_write && !self.bytes.is_empty() {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            self.bytes.push(bytes[0]);
            Ok(1)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.flushed = true;
            if self.fail_flush {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            Ok(())
        }
    }

    for (fail_write, fail_flush, error, bytes) in [
        (false, false, None, &b"<svg/>"[..]),
        (
            true,
            false,
            Some(io::ErrorKind::PermissionDenied),
            &b"<"[..],
        ),
        (false, true, Some(io::ErrorKind::BrokenPipe), &b"<svg/>"[..]),
    ] {
        let mut output = Writer {
            fail_write,
            fail_flush,
            ..Writer::default()
        };
        let result = write_bytes(&mut output, b"<svg/>");
        assert_eq!(result.err().map(|err| err.kind()), error);
        assert_eq!(output.bytes, bytes);
        assert_eq!(output.flushed, !fail_write);
    }
}

#[test]
fn rendering_error_does_not_open_the_destination() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("output.svg");
    let output = Output::File(path.clone());
    let render = || {
        render_to_output(&output, || Err(anyhow::anyhow!("render failed").into()))
            .unwrap_err()
            .to_string()
    };

    assert_eq!(render(), "render failed");
    assert!(!path.exists());

    std::fs::write(&path, b"original").unwrap();
    assert_eq!(render(), "render failed");
    assert_eq!(std::fs::read(&path).unwrap(), b"original");
}
