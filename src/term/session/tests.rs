use super::*;

use portable_pty::ChildKiller;

#[cfg(unix)]
#[test]
fn feed_error_stops_and_cleans_up_the_session() {
    for (panics, expected) in [
        (false, "test feed failure"),
        (true, "terminal output processing panicked"),
    ] {
        let mut command = CommandBuilder::new("sh");
        let directory = tempfile::tempdir().unwrap();
        let completion = directory.path().join("finished");
        command.args([
            "-c",
            r#"printf ready; sleep 5 </dev/null >/dev/null 2>&1; touch "$1""#,
            "sh",
        ]);
        command.arg(&completion);
        let error = run(command, None, (80, 24), |mut reader, _| {
            let mut ready = [0; 5];
            io::Read::read_exact(&mut reader, &mut ready)?;
            assert_eq!(&ready, b"ready");
            assert!(!panics, "test feed panic");
            Err(anyhow!("test feed failure"))
        })
        .unwrap_err();

        assert_eq!(error.to_string(), expected);
        assert!(!completion.exists());
    }
}

#[test]
fn shutdown_reports_response_transport_results_after_releasing_the_pty() {
    struct Transport {
        release: Receiver<()>,
        write_error: bool,
        flush_error: bool,
        written: Vec<u8>,
    }

    impl Write for Transport {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if self.written.is_empty() {
                self.release.recv().unwrap();
            }
            if self.write_error {
                return Err(io::Error::new(
                    io::ErrorKind::ConnectionReset,
                    "response write failed",
                ));
            }
            self.written.push(data[0]);
            Ok(1)
        }

        fn flush(&mut self) -> io::Result<()> {
            assert_eq!(self.written, b"data");
            if self.flush_error {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "response flush failed",
                ));
            }
            Ok(())
        }
    }

    for (write_error, flush_error, expected) in [
        (false, false, None),
        (
            true,
            false,
            Some((io::ErrorKind::ConnectionReset, "response write failed")),
        ),
        (
            false,
            true,
            Some((io::ErrorKind::WriteZero, "response flush failed")),
        ),
    ] {
        let (release, transport) = channel();
        let (stop, _) = channel();
        let (mut writer, result) = ThreadedWriter::new(
            Box::new(Transport {
                release: transport,
                write_error,
                flush_error,
                written: Vec::new(),
            }),
            stop,
        );
        let (finished, feed) = channel();
        let outcome = thread::scope(|scope| {
            let processing = scope.spawn(move || {
                feed.recv_timeout(Duration::from_secs(2))?;
                Ok(())
            });
            finish(
                || {
                    writer.write_all(b"data").unwrap();
                    writer.flush().unwrap();
                    drop(writer);
                    Ok(portable_pty::ExitStatus::with_exit_code(0))
                },
                || {
                    release.send(()).unwrap();
                    finished.send(()).unwrap();
                },
                processing,
                result,
                Duration::from_secs(2),
            )
        });
        assert_eq!(
            outcome.err().map(|error| {
                let error = error.downcast::<io::Error>().unwrap();
                (error.kind(), error.to_string())
            }),
            expected.map(|(kind, message)| (kind, message.to_owned()))
        );
    }
}

#[test]
fn shutdown_handles_missing_response_results_and_preserves_wait_errors() {
    for (wait_fails, feed_fails, disconnect, expected) in [
        (true, false, false, io::ErrorKind::Interrupted),
        (false, true, false, io::ErrorKind::InvalidData),
        (false, false, false, io::ErrorKind::TimedOut),
        (false, false, true, io::ErrorKind::BrokenPipe),
    ] {
        let (sender, result) = channel();
        let (finished, watchdog) = channel::<()>();
        let sender = (!disconnect).then_some(sender);
        let watchdog = thread::spawn(move || {
            let _ = watchdog.recv_timeout(Duration::from_secs(2));
            drop(sender);
        });
        let error = thread::scope(|scope| {
            finish(
                || {
                    if wait_fails {
                        return Err(io::ErrorKind::Interrupted.into());
                    }
                    Ok(portable_pty::ExitStatus::with_exit_code(0))
                },
                || {},
                scope.spawn(|| {
                    if feed_fails {
                        return Err(
                            io::Error::new(io::ErrorKind::InvalidData, "output failed").into()
                        );
                    }
                    Ok(())
                }),
                result,
                Duration::ZERO,
            )
        })
        .unwrap_err();
        drop(finished);
        watchdog.join().unwrap();
        assert_eq!(error.downcast_ref::<io::Error>().unwrap().kind(), expected);
    }
}

#[derive(Debug)]
struct ChildProbe {
    calls: Vec<&'static str>,
    kill_result: io::Result<()>,
}

impl ChildKiller for ChildProbe {
    fn kill(&mut self) -> io::Result<()> {
        self.calls.push("kill");
        mem::replace(&mut self.kill_result, Ok(()))
    }

    fn clone_killer(&self) -> Box<dyn ChildKiller + Send + Sync> {
        unreachable!("no worker should be started")
    }
}

impl Child for ChildProbe {
    fn try_wait(&mut self) -> io::Result<Option<portable_pty::ExitStatus>> {
        self.calls.push("try_wait");
        Ok(None)
    }

    fn wait(&mut self) -> io::Result<portable_pty::ExitStatus> {
        self.calls.push("wait");
        Ok(portable_pty::ExitStatus::with_exit_code(1))
    }

    fn process_id(&self) -> Option<u32> {
        None
    }

    #[cfg(windows)]
    fn as_raw_handle(&self) -> Option<std::os::windows::io::RawHandle> {
        None
    }
}

#[test]
fn writer_acquisition_failure_reaps_the_spawned_child() {
    for (kill_result, expected) in [
        (Ok(()), ["kill", "wait"]),
        (
            Err(io::ErrorKind::PermissionDenied.into()),
            ["kill", "try_wait"],
        ),
    ] {
        let mut child = ChildProbe {
            calls: Vec::new(),
            kill_result,
        };
        let Err(error) = acquire_writer(&mut child, || Err(anyhow!("writer unavailable"))) else {
            panic!("writer acquisition unexpectedly succeeded");
        };
        assert_eq!(error.to_string(), "writer unavailable");
        assert_eq!(child.calls, expected);
    }
}

#[test]
fn response_failure_stops_a_child_waiting_for_a_reply() {
    struct FailingTransport(Receiver<()>);

    impl Write for FailingTransport {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(
                io::ErrorKind::ConnectionReset,
                "lost response",
            ))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Drop for FailingTransport {
        fn drop(&mut self) {
            let _ = self.0.recv_timeout(Duration::from_secs(5));
        }
    }

    let (release, gate) = channel();
    let (stop, stop_requested) = channel();
    let (mut writer, result) = ThreadedWriter::new(Box::new(FailingTransport(gate)), stop.clone());
    let (done, watchdog) = channel::<()>();
    let watchdog = thread::spawn(move || {
        if watchdog.recv_timeout(Duration::from_secs(2)) == Err(RecvTimeoutError::Timeout) {
            let _ = stop.send(());
            return true;
        }
        false
    });

    let mut child = ChildProbe {
        calls: Vec::new(),
        kill_result: Ok(()),
    };
    writer.write_all(b"reply").unwrap();
    let error = thread::scope(|scope| {
        finish(
            || wait_for_child(&mut child, None, &stop_requested),
            || {},
            scope.spawn(|| Err(io::Error::from(io::ErrorKind::BrokenPipe).into())),
            result,
            Duration::from_secs(2),
        )
    })
    .unwrap_err();
    drop(release);
    drop(done);
    assert!(
        !watchdog.join().unwrap(),
        "worker failed to request child stop"
    );
    assert_eq!(&child.calls[child.calls.len() - 2..], ["kill", "wait"]);
    assert_eq!(
        error.downcast_ref::<io::Error>().unwrap().kind(),
        io::ErrorKind::ConnectionReset
    );
}

#[test]
fn successful_response_result_waits_for_transport_drop() {
    struct GatedDrop {
        dropping: Sender<()>,
        release: Receiver<()>,
    }

    impl Write for GatedDrop {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Drop for GatedDrop {
        fn drop(&mut self) {
            self.dropping.send(()).unwrap();
            let _ = self.release.recv_timeout(Duration::from_secs(2));
        }
    }

    let (dropping, started) = channel();
    let (release, gate) = channel();
    let (stop, _) = channel();
    let (writer, result) = ThreadedWriter::new(
        Box::new(GatedDrop {
            dropping,
            release: gate,
        }),
        stop,
    );
    drop(writer);
    started.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(matches!(
        result.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    ));
    release.send(()).unwrap();
    result
        .recv_timeout(Duration::from_secs(2))
        .unwrap()
        .unwrap();
}

#[cfg(windows)]
#[test]
fn windows_child_can_exit_with_code_259_without_a_timeout() {
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    #[derive(Debug)]
    struct WindowsChild(std::process::Child);

    impl ChildKiller for WindowsChild {
        fn kill(&mut self) -> io::Result<()> {
            self.0.kill()
        }

        fn clone_killer(&self) -> Box<dyn ChildKiller + Send + Sync> {
            self.0.clone_killer()
        }
    }

    impl Child for WindowsChild {
        fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
            // Match portable-pty's interpretation of STILL_ACTIVE as pending.
            Ok(self
                .0
                .try_wait()?
                .filter(|status| status.code() != Some(259))
                .map(Into::into))
        }

        fn wait(&mut self) -> io::Result<ExitStatus> {
            self.0.wait().map(Into::into)
        }

        fn process_id(&self) -> Option<u32> {
            Some(self.0.id())
        }

        fn as_raw_handle(&self) -> Option<std::os::windows::io::RawHandle> {
            Child::as_raw_handle(&self.0)
        }
    }

    let (finished, result) = channel();
    let (stop, stop_requested) = channel();
    thread::spawn(move || {
        let child = Command::new("cmd.exe")
            .args(["/D", "/C", "exit", "259"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let status = wait_for_child(&mut WindowsChild(child), None, &stop_requested);
        let _ = finished.send(status);
    });

    let status = match result.recv_timeout(Duration::from_secs(10)) {
        Ok(status) => status.unwrap(),
        Err(RecvTimeoutError::Timeout) => {
            let _ = stop.send(());
            let _ = result.recv_timeout(Duration::from_secs(2));
            panic!("Windows child did not report an exit status before the deadline");
        }
        Err(error) => panic!("Windows fixture stopped without an exit status: {error}"),
    };
    assert_eq!(status.exit_code(), 259);
}
