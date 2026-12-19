use super::*;

#[test]
fn test_threaded_writer_reports_broken_pipe() {
    struct FailingWriter;

    impl io::Write for FailingWriter {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::Other.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let mut writer = ThreadedWriter::new(Box::new(FailingWriter));
    io::Write::write(&mut writer, b"data").unwrap();

    // The writer thread exits after the failed write, so a flush eventually fails.
    let err = (0..1000)
        .find_map(|_| {
            std::thread::sleep(Duration::from_millis(1));
            io::Write::flush(&mut writer).err()
        })
        .unwrap();
    assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);
}

#[derive(Debug, Clone)]
struct FakeKiller(Arc<Mutex<usize>>);

impl ChildKiller for FakeKiller {
    fn kill(&mut self) -> io::Result<()> {
        *self.0.lock().unwrap() += 1;
        Ok(())
    }

    fn clone_killer(&self) -> Box<dyn ChildKiller + Send + Sync> {
        Box::new(self.clone())
    }
}

#[test]
fn test_stop_on_failure_kills_only_on_failure() {
    let kills = Arc::new(Mutex::new(0));
    let killer = || Box::new(FakeKiller(kills.clone()));
    let exited = AtomicBool::new(false);

    assert!(stop_on_failure(killer(), &exited, || Ok(())).is_ok());
    assert_eq!(*kills.lock().unwrap(), 0);

    assert!(stop_on_failure(killer(), &exited, || Err(anyhow!("failure"))).is_err());
    assert_eq!(*kills.lock().unwrap(), 1);

    assert!(stop_on_failure(killer(), &exited, || panic!("failure")).is_err());
    assert_eq!(*kills.lock().unwrap(), 2);
}

#[test]
fn test_stop_on_failure_does_not_kill_after_exit() {
    let kills = Arc::new(Mutex::new(0));
    let exited = AtomicBool::new(true);

    let result = stop_on_failure(Box::new(FakeKiller(kills.clone())), &exited, || {
        Err(anyhow!("failure"))
    });
    assert!(result.is_err());
    assert_eq!(*kills.lock().unwrap(), 0);
}

#[cfg(unix)]
#[test]
fn feed_error_stops_and_cleans_up_the_session() {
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
        Err(anyhow!("test feed failure"))
    })
    .unwrap_err();

    assert_eq!(error.to_string(), "test feed failure");
    assert!(!completion.exists());
}

#[test]
fn shutdown_errors_release_the_pty_before_joining_the_feed() {
    for (status, flushed, expected) in [
        (
            Ok(portable_pty::ExitStatus::with_exit_code(0)),
            Err(io::ErrorKind::BrokenPipe.into()),
            io::ErrorKind::BrokenPipe,
        ),
        (
            Err(io::ErrorKind::Interrupted.into()),
            Err(io::ErrorKind::BrokenPipe.into()),
            io::ErrorKind::Interrupted,
        ),
    ] {
        let (release, reader) = channel();
        let finished = AtomicBool::new(false);
        let error = thread::scope(|scope| {
            let finished = &finished;
            let processing = scope.spawn(move || {
                reader.recv_timeout(Duration::from_secs(2))?;
                finished.store(true, Ordering::SeqCst);
                Ok(())
            });
            let result = finish(
                || (status, flushed),
                || release.send(()).unwrap(),
                processing,
            );
            assert!(finished.load(Ordering::SeqCst));
            result
        })
        .unwrap_err();
        assert_eq!(error.downcast_ref::<io::Error>().unwrap().kind(), expected);
    }
}

#[test]
fn threaded_writer_disconnects_after_failed_flush() {
    struct FailingFlush(Sender<()>);

    impl Write for FailingFlush {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }

    impl Drop for FailingFlush {
        fn drop(&mut self) {
            self.0.send(()).unwrap();
        }
    }

    let (closed, worker) = channel();
    let mut writer = ThreadedWriter::new(Box::new(FailingFlush(closed)));
    writer.flush().unwrap();
    worker.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(
        writer.write(b"data").unwrap_err().kind(),
        io::ErrorKind::BrokenPipe
    );
}

#[test]
fn writer_acquisition_failure_reaps_the_spawned_child() {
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
