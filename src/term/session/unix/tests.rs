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
fn released_writer_stops_on_backpressure_without_polling() {
    struct Blocked;
    impl Write for Blocked {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::WouldBlock.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let io = PtyIo {
        child: Box::new(super::super::tests::ChildProbe {
            calls: Vec::new(),
            exit_on_second_poll: false,
            kill_result: Ok(()),
        }),
        input: Box::new(io::empty()),
        writer: Box::new(Blocked),
    };
    let StartedPty {
        io: PtyIo { mut writer, .. },
        release,
    } = assemble(
        io,
        |input, _| input,
        || panic!("poll after release deadline"),
    );
    release.0.set(Instant::now() - DRAIN_LIMIT).unwrap();
    assert_eq!(
        writer.write(b"reply").unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
}
