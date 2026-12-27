use std::{
    io::{self, Read, Write},
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

use anyhow::Result;
use nix::{
    errno::Errno,
    fcntl::{FcntlArg, OFlag, fcntl},
    poll::{PollFd, PollFlags, poll},
};
use portable_pty::{Child, CommandBuilder, ExitStatus, MasterPty, PtyPair, SlavePty};

use super::{PtyIo, StartedPty};

pub(super) fn start(pair: PtyPair, cmd: CommandBuilder) -> Result<StartedPty> {
    let fd = nonblocking(pair.master.as_ref())?;
    let io = PtyIo::start(&pair, cmd)?;
    Ok(assemble(
        io,
        |input, shutdown| Box::new(Reader::new(input, pair.slave, pair.master, shutdown)),
        move || {
            let mut fds = [PollFd::new(fd.as_fd(), PollFlags::POLLOUT)];
            poll(&mut fds, 10u16)
        },
    ))
}

fn assemble(
    io: PtyIo,
    reader: impl FnOnce(Box<dyn Read + Send>, Shutdown) -> Box<dyn Read + Send>,
    poll: impl FnMut() -> nix::Result<i32> + Send + 'static,
) -> StartedPty {
    let shutdown = Shutdown::default();
    StartedPty {
        io: PtyIo {
            child: io.child,
            input: reader(io.input, shutdown.clone()),
            writer: Box::new(Writer {
                output: io.writer,
                poll,
                shutdown: shutdown.clone(),
            }),
        },
        release: Release(shutdown),
    }
}

pub(super) struct Release(Shutdown);

impl Release {
    pub(super) fn finish(self) {
        log::debug!("drain ready PTY output after shutdown");
        let _ = self.0.set(Instant::now());
    }
}

pub(super) fn poll_child_exit(child: &mut dyn Child) -> io::Result<Option<ExitStatus>> {
    child.try_wait()
}

const DRAIN_LIMIT: Duration = Duration::from_secs(1);

type Shutdown = Arc<OnceLock<Instant>>;

fn nonblocking(master: &dyn MasterPty) -> io::Result<OwnedFd> {
    let fd = master_fd(master)?;
    let writer_fd = fd.try_clone_to_owned()?;
    let flags = OFlag::from_bits_retain(fcntl(fd, FcntlArg::F_GETFL)?);
    fcntl(fd, FcntlArg::F_SETFL(flags | OFlag::O_NONBLOCK))?;
    Ok(writer_fd)
}

fn master_fd(master: &dyn MasterPty) -> io::Result<BorrowedFd<'_>> {
    let fd = master.as_raw_fd().ok_or(io::ErrorKind::Unsupported)?;
    // The master owns the descriptor throughout the borrow.
    Ok(unsafe { BorrowedFd::borrow_raw(fd) })
}

/// The master duplicates share nonblocking status. Wait for write capacity on
/// the response worker, preserving partial writes and avoiding a stranded
/// worker when the slave remains open after shutdown.
struct Writer<P> {
    output: Box<dyn Write + Send>,
    poll: P,
    shutdown: Shutdown,
}

impl<P: FnMut() -> nix::Result<i32>> Write for Writer<P> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        write_when_ready(
            || self.output.write(bytes),
            || {
                self.shutdown
                    .get()
                    .is_some_and(|start| start.elapsed() >= DRAIN_LIMIT)
            },
            &mut self.poll,
        )
    }

    fn flush(&mut self) -> io::Result<()> {
        self.output.flush()
    }
}

fn write_when_ready(
    mut write: impl FnMut() -> io::Result<usize>,
    expired: impl Fn() -> bool,
    mut poll: impl FnMut() -> nix::Result<i32>,
) -> io::Result<usize> {
    loop {
        match write() {
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            result => return result,
        }
        if expired() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "PTY response writer did not stop",
            ));
        }
        match poll() {
            Ok(_) | Err(Errno::EINTR) => {}
            Err(error) => return Err(error.into()),
        }
    }
}

struct Reader {
    input: Box<dyn Read + Send>,
    // Keep the slave open while polling and reading so a last close followed
    // by a reopen cannot race a ready read on the master.
    _slave: Box<dyn SlavePty + Send>,
    master: Box<dyn MasterPty + Send>,
    shutdown: Shutdown,
}

impl Reader {
    fn new(
        input: Box<dyn Read + Send>,
        slave: Box<dyn SlavePty + Send>,
        master: Box<dyn MasterPty + Send>,
        shutdown: Shutdown,
    ) -> Self {
        Self {
            input,
            _slave: slave,
            master,
            shutdown,
        }
    }
}

impl Read for Reader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let fd = master_fd(self.master.as_ref())?;
        read_ready(
            || self.shutdown.get().map(Instant::elapsed),
            |timeout| {
                let mut fds = [PollFd::new(fd, PollFlags::POLLIN)];
                let count = poll(&mut fds, timeout)?;
                Ok((count, fds[0].revents().unwrap_or_else(PollFlags::empty)))
            },
            || self.input.read(buffer),
        )
    }
}

fn read_ready(
    elapsed: impl Fn() -> Option<Duration>,
    mut poll: impl FnMut(u16) -> nix::Result<(i32, PollFlags)>,
    mut read: impl FnMut() -> io::Result<usize>,
) -> io::Result<usize> {
    loop {
        let elapsed = elapsed();
        // Drain available output after shutdown without waiting for a descendant
        // to write or close the slave. The deadline also bounds continuous output.
        match poll(if elapsed.is_some() { 0 } else { 10 }) {
            Ok((0, _)) if elapsed.is_none() => continue,
            Err(Errno::EINTR) => continue,
            Ok((_, events)) if events.contains(PollFlags::POLLIN) => {
                if elapsed.is_some_and(|elapsed| elapsed >= DRAIN_LIMIT) {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "PTY output still pending after the drain deadline",
                    ));
                }
                match read() {
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                        ) =>
                    {
                        continue;
                    }
                    result => return result,
                }
            }
            result => return result.map(|_| 0).map_err(Into::into),
        }
    }
}

#[cfg(test)]
mod tests;
