use super::*;

use portable_pty::ChildKiller;

#[test]
fn feed_failure_requests_child_cleanup() {
    for (panics, expected) in [
        (false, "test feed failure"),
        (true, "terminal output processing panicked"),
    ] {
        let (stop, requested) = channel();
        let error = process_output(
            || {
                assert!(!panics, "test feed panic");
                Err(anyhow!("test feed failure").into())
            },
            stop,
        )
        .unwrap_err();
        assert_eq!(error.to_string(), expected);

        requested
            .try_recv()
            .expect("feed failure must request shutdown");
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
                feed.recv_timeout(Duration::from_secs(2)).unwrap();
                Ok(())
            });
            finish(
                || {
                    writer.write_all(b"data").unwrap();
                    writer.flush().unwrap();
                    drop(writer);
                    Ok(())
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
                let Error::Io(error) = error else {
                    panic!("{error}")
                };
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
                        return Err(io::Error::from(io::ErrorKind::Interrupted).into());
                    }
                    Ok(())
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
        assert!(matches!(error, Error::Io(e) if e.kind() == expected));
    }
}

#[derive(Debug)]
pub(super) struct ChildProbe {
    pub(super) calls: Vec<&'static str>,
    pub(super) kill_result: io::Result<()>,
    pub(super) exit_on_second_poll: bool,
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
        Ok((self.exit_on_second_poll && self.calls.len() == 2)
            .then(|| portable_pty::ExitStatus::with_exit_code(0)))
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
            exit_on_second_poll: false,
            kill_result,
        };
        let Err(error) = acquire_writer(&mut child, || Err(anyhow!("writer unavailable").into()))
        else {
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
        exit_on_second_poll: false,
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
    assert!(matches!(error, Error::Io(e) if e.kind() == io::ErrorKind::ConnectionReset));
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

#[test]
fn exit_during_stop_wait_takes_precedence_over_signaling() {
    for timeout in [Some(Duration::ZERO), None] {
        let (stop, requests) = channel();
        if timeout.is_none() {
            stop.send(()).unwrap();
        }
        let mut child = ChildProbe {
            calls: Vec::new(),
            kill_result: Ok(()),
            exit_on_second_poll: true,
        };
        wait_for_child(&mut child, timeout, &requests).unwrap();
        assert_eq!(child.calls, ["try_wait", "try_wait"]);
    }
}

#[test]
fn worker_stop_takes_precedence_over_an_expired_deadline() {
    let (stop, requests) = channel();
    stop.send(()).unwrap();
    let mut child = ChildProbe {
        calls: Vec::new(),
        kill_result: Ok(()),
        exit_on_second_poll: false,
    };
    wait_for_child(&mut child, Some(Duration::ZERO), &requests).unwrap();
    assert_eq!(child.calls, ["try_wait", "try_wait", "kill", "wait"]);
}

#[test]
fn worker_failures_take_precedence_over_command_timeout() {
    use io::ErrorKind::{ConnectionReset, InvalidData};

    for (processing, response, expected) in [
        (Err(InvalidData), Ok(()), InvalidData),
        (Ok(()), Err(ConnectionReset), ConnectionReset),
    ] {
        let (sender, received) = channel();
        sender.send(response.map_err(io::Error::from)).unwrap();
        let limit = Duration::from_secs(5);
        let error = thread::scope(|scope| {
            finish(
                || Err(Error::Timeout { limit }),
                || {},
                scope.spawn(|| processing.map_err(|kind| Error::Io(kind.into()))),
                received,
                Duration::ZERO,
            )
        })
        .unwrap_err();
        assert!(
            matches!(&error, Error::Io(e) if e.kind() == expected),
            "expected {expected:?}, got {error:?}"
        );
    }
}
