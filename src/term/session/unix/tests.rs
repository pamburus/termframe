use super::*;

#[test]
fn shutdown_drains_queued_output_until_the_deadline() {
    let ready = |timeout| {
        assert_eq!(timeout, 0);
        Ok((1, PollFlags::POLLIN))
    };
    assert_eq!(
        read_ready(|| Some(Duration::ZERO), ready, || Ok(3)).unwrap(),
        3
    );
    let error = read_ready(
        || Some(Duration::from_secs(1)),
        ready,
        || panic!("read after deadline"),
    )
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    let count = read_ready(
        || Some(Duration::from_secs(1)),
        |_| Ok((0, PollFlags::empty())),
        || panic!("idle descriptor"),
    )
    .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn polling_retries_after_interrupt_and_stops_at_hangup() {
    let mut results = [Err(Errno::EINTR), Ok((1, PollFlags::POLLHUP))].into_iter();
    let result = read_ready(
        || None,
        |timeout| {
            assert_eq!(timeout, 10);
            results.next().unwrap()
        },
        || panic!("hangup without queued bytes"),
    )
    .unwrap();
    assert_eq!(result, 0);
    assert!(results.next().is_none());
}

#[test]
fn polling_propagates_an_error() {
    let error = read_ready(|| None, |_| Err(Errno::EINVAL), || panic!("poll failed")).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(Errno::EINVAL as i32));
}

#[test]
fn idle_reader_stops_polling_when_shutdown_starts() {
    let mut timeouts = [10, 0].into_iter();
    let elapsed = std::cell::RefCell::new([None, Some(Duration::ZERO)].into_iter());
    let result = read_ready(
        || elapsed.borrow_mut().next().unwrap(),
        |timeout| {
            assert_eq!(timeouts.next(), Some(timeout));
            Ok((0, PollFlags::empty()))
        },
        || panic!("idle descriptor"),
    );
    assert_eq!(result.unwrap(), 0);
    assert_eq!(timeouts.next(), None);
}

#[test]
fn reader_stops_after_the_deadline_with_pty_data_still_ready() {
    use std::{fs::OpenOptions, io::Write};

    let portable_pty::PtyPair { slave, master } = portable_pty::native_pty_system()
        .openpty(portable_pty::PtySize::default())
        .unwrap();
    let mut sender = OpenOptions::new()
        .write(true)
        .open(master.tty_name().unwrap())
        .unwrap();
    sender.write_all(b"queued").unwrap();

    let fd = master.as_raw_fd().unwrap();
    // The master owns the descriptor until it is moved into the reader.
    let fd = unsafe { BorrowedFd::borrow_raw(fd) };
    let mut ready = [PollFd::new(fd, PollFlags::POLLIN)];
    assert_eq!(poll(&mut ready, 1000u16).unwrap(), 1);
    assert!(ready[0].revents().unwrap().contains(PollFlags::POLLIN));

    let shutdown = Shutdown::default();
    shutdown
        .set(Instant::now() - Duration::from_secs(10))
        .unwrap();
    let mut reader = Reader::new(master.try_clone_reader().unwrap(), slave, master, shutdown);
    let error = reader.read(&mut [0; 8]).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(error.to_string().contains("PTY output still pending"));
}

#[test]
fn read_repolls_if_ready_bytes_are_discarded() {
    let mut polls = [Ok((1, PollFlags::POLLIN)), Ok((0, PollFlags::empty()))].into_iter();
    let mut reads = [Err(io::ErrorKind::WouldBlock.into())].into_iter();
    let result = read_ready(
        || Some(Duration::ZERO),
        |timeout| {
            assert_eq!(timeout, 0);
            polls.next().unwrap()
        },
        || reads.next().unwrap(),
    );
    assert_eq!(result.unwrap(), 0);
    assert!(reads.next().is_none());
    assert!(polls.next().is_none());
}

#[cfg(target_os = "macos")]
#[test]
fn flushing_the_slave_between_poll_and_read_does_not_block() {
    use std::{fs::OpenOptions, sync::mpsc, thread};

    struct FlushBeforeRead {
        slave: std::fs::File,
        input: Box<dyn Read + Send>,
    }

    impl Read for FlushBeforeRead {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            use nix::sys::termios::{FlushArg, tcflush};

            tcflush(&self.slave, FlushArg::TCOFLUSH)?;
            self.input.read(buffer)
        }
    }

    let portable_pty::PtyPair { slave, master } = portable_pty::native_pty_system()
        .openpty(portable_pty::PtySize::default())
        .unwrap();
    let _writer_fd = nonblocking(master.as_ref()).unwrap();
    let mut sender = OpenOptions::new()
        .write(true)
        .open(master.tty_name().unwrap())
        .unwrap();
    sender.write_all(b"queued").unwrap();
    let mut fds = [PollFd::new(
        master_fd(master.as_ref()).unwrap(),
        PollFlags::POLLIN,
    )];
    assert_eq!(poll(&mut fds, 1000u16).unwrap(), 1);
    assert!(fds[0].revents().unwrap().contains(PollFlags::POLLIN));

    let input = FlushBeforeRead {
        slave: sender,
        input: master.try_clone_reader().unwrap(),
    };
    let shutdown = Shutdown::default();
    shutdown.set(Instant::now()).unwrap();
    let mut reader = Reader::new(Box::new(input), slave, master, shutdown);
    let (done, result) = mpsc::channel();
    let worker = thread::spawn(move || done.send(reader.read(&mut [0; 8])).unwrap());
    let count = result
        .recv_timeout(Duration::from_secs(2))
        .expect("read blocked after flush")
        .unwrap();
    worker.join().unwrap();
    assert_eq!(count, 0);
}

#[test]
fn response_writer_polls_before_retrying_a_short_write() {
    use std::cell::Cell;

    let step = Cell::new(0);
    let size = write_when_ready(
        || match step.replace(step.get() + 1) {
            0 => Err(io::ErrorKind::WouldBlock.into()),
            2 => Ok(2),
            step => panic!("unexpected write at step {step}"),
        },
        || false,
        || {
            assert_eq!(step.replace(step.get() + 1), 1);
            Ok(1)
        },
    )
    .unwrap();
    assert_eq!(size, 2);
    assert_eq!(step.get(), 3);
}

#[test]
fn response_writer_propagates_poll_failure_or_shutdown_timeout() {
    let blocked = || Err(io::ErrorKind::WouldBlock.into());
    let error = write_when_ready(blocked, || false, || Err(Errno::EINVAL)).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(Errno::EINVAL as i32));
    let error = write_when_ready(blocked, || true, || panic!("poll after deadline")).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
}

#[test]
fn response_writer_retries_on_the_polling_descriptor() {
    struct BackpressuredOnce(bool);

    impl Write for BackpressuredOnce {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if std::mem::replace(&mut self.0, false) {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let fd = std::fs::File::options()
        .write(true)
        .open("/dev/null")
        .unwrap()
        .into();
    let mut writer = Writer {
        output: Box::new(BackpressuredOnce(true)),
        fd,
        shutdown: Shutdown::default(),
    };
    assert_eq!(writer.write(b"reply").unwrap(), 5);

    writer.output = Box::new(BackpressuredOnce(true));
    writer
        .shutdown
        .set(Instant::now() - Duration::from_secs(10))
        .unwrap();
    assert_eq!(
        writer.write(b"reply").unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
}

#[test]
fn unix_start_installs_a_writer_that_handles_backpressure_at_shutdown() {
    use std::fs::OpenOptions;

    use nix::sys::termios::{SetArg, cfmakeraw, tcgetattr, tcsetattr};

    let pair = portable_pty::native_pty_system()
        .openpty(portable_pty::PtySize::default())
        .unwrap();
    let slave = OpenOptions::new()
        .read(true)
        .write(true)
        .open(pair.master.tty_name().unwrap())
        .unwrap();
    let mut settings = tcgetattr(&slave).unwrap();
    cfmakeraw(&mut settings);
    tcsetattr(&slave, SetArg::TCSANOW, &settings).unwrap();
    let mut command = CommandBuilder::new("sleep");
    command.arg("8");
    let StartedPty {
        io: PtyIo {
            mut child,
            mut writer,
            ..
        },
        release,
    } = start(pair, command).unwrap();

    release
        .0
        .set(Instant::now() - Duration::from_secs(10))
        .unwrap();
    // Use the installed writer to fill the queue and observe backpressure in
    // the same write. The kernel can still accept bytes after an earlier
    // write reports WouldBlock.
    let mut bytes_written = 0;
    let error = (0..128).find_map(|_| match writer.write(&[0; 1024]) {
        Ok(count) => {
            bytes_written += count;
            None
        }
        Err(error) => Some(error),
    });
    let _ = child.kill();
    child.wait().unwrap();

    assert!(bytes_written > 0, "PTY writer accepted no bytes");
    assert_eq!(
        error.expect("PTY input queue did not fill").kind(),
        io::ErrorKind::TimedOut
    );
}
