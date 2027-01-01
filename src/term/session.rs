use std::{
    io::{self, BufReader, BufWriter, Read, Write},
    mem,
    panic::{self, AssertUnwindSafe},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::anyhow;
use portable_pty::{Child, CommandBuilder, PtyPair, PtySize, native_pty_system};

use super::{Error, Result};

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use unix as imp;
#[cfg(windows)]
use windows as imp;

const RESPONSE_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(1);

pub(super) fn run(
    mut cmd: CommandBuilder,
    timeout: Option<Duration>,
    (cols, rows): (u16, u16),
    feed: impl FnOnce(BufReader<Box<dyn io::Read + Send>>, &mut dyn Write) -> Result<()> + Send,
) -> Result<()> {
    if cmd.get_cwd().is_none() {
        cmd.cwd(".");
    }

    let pair = native_pty_system().openpty(PtySize {
        cols,
        rows,
        pixel_width: 0,
        pixel_height: 0,
    })?;
    let StartedPty {
        io: PtyIo {
            mut child,
            input,
            writer,
        },
        release,
    } = imp::start(pair, cmd)?;
    let reader = BufReader::new(input);
    let (stop, stop_requested) = channel();
    let (writer, response_result) = ThreadedWriter::new(writer, stop.clone());
    let writer = DetachableWriter::new(Box::new(BufWriter::new(writer)));

    thread::scope(|s| {
        let mut wr = writer.clone();
        let feed_stop = stop.clone();
        let thread = s.spawn(move || process_output(|| feed(reader, &mut wr), feed_stop));

        finish(
            || {
                let status = wait_for_child(child.as_mut(), timeout, &stop_requested);

                log::debug!("drop writer");
                // A disconnected queue is reported by the worker result below.
                let _ = writer.detach().flush();
                log::debug!("drop child");
                drop(child);
                status
            },
            || release.finish(),
            thread,
            response_result,
            RESPONSE_SHUTDOWN_TIMEOUT,
        )
    })
}

fn process_output(feed: impl FnOnce() -> Result<()>, stop: Sender<()>) -> Result<()> {
    let result = panic::catch_unwind(AssertUnwindSafe(feed))
        .unwrap_or_else(|_| Err(anyhow!("terminal output processing panicked").into()));
    if let Err(error) = &result {
        log::debug!("output processing failed: {error:#}");
        let _ = stop.send(());
    }
    result
}

struct StartedPty {
    io: PtyIo,
    release: imp::Release,
}

struct PtyIo {
    child: Box<dyn Child + Send + Sync>,
    input: Box<dyn Read + Send>,
    writer: Box<dyn Write + Send>,
}

impl PtyIo {
    fn start(pair: &PtyPair, cmd: CommandBuilder) -> Result<Self> {
        let input = pair.master.try_clone_reader()?;
        let mut child = pair.slave.spawn_command(cmd)?;
        let writer = acquire_writer(child.as_mut(), || Ok(pair.master.take_writer()?))?;
        Ok(Self {
            child,
            input,
            writer,
        })
    }
}

fn acquire_writer(
    child: &mut dyn Child,
    acquire: impl FnOnce() -> Result<Box<dyn Write + Send>>,
) -> Result<Box<dyn Write + Send>> {
    acquire().inspect_err(|_| {
        // This path owns the unreaped child and has not started the timeout or feed workers.
        if let Err(error) = child.kill() {
            log::warn!("could not stop child after PTY writer acquisition failed: {error}");
            // Reap an already-exited child without waiting on a potentially live one.
            let _ = child.try_wait();
        } else {
            let _ = child.wait();
        }
    })
}

fn finish(
    wait_and_flush: impl FnOnce() -> Result<()>,
    release: impl FnOnce(),
    processing: thread::ScopedJoinHandle<'_, Result<()>>,
    response_result: Receiver<io::Result<()>>,
    response_timeout: Duration,
) -> Result<()> {
    let status = wait_and_flush();
    release();
    log::debug!("join processing thread");
    let processed = processing
        .join()
        .expect("output processing panics are caught");
    // A timeout is recoverable only if both workers finished successfully.
    if !matches!(status, Ok(()) | Err(Error::Timeout { .. })) {
        return status;
    }
    // The transport may still be blocked in a write, even after output processing finishes.
    // Give the worker time to drain the queue without joining it indefinitely.
    match response_result.recv_timeout(response_timeout) {
        Ok(result) => {
            result?;
            processed?;
            status
        }
        Err(error) => {
            processed?;
            let (kind, message) = match error {
                RecvTimeoutError::Timeout => {
                    (io::ErrorKind::TimedOut, "PTY response writer did not stop")
                }
                RecvTimeoutError::Disconnected => (
                    io::ErrorKind::BrokenPipe,
                    "PTY response worker stopped without a result",
                ),
            };
            Err(io::Error::new(kind, message).into())
        }
    }
}

/// A writer that sends data to a separate thread for writing.
struct ThreadedWriter {
    sender: Sender<WriterMessage>,
}

impl ThreadedWriter {
    /// Creates a new threaded writer.
    fn new(
        mut writer: Box<dyn io::Write + Send>,
        stop: Sender<()>,
    ) -> (Self, Receiver<io::Result<()>>) {
        let (sender, receiver) = channel();
        let (complete, result) = channel();

        thread::spawn(move || {
            let outcome = write_responses(writer.as_mut(), &receiver);
            drop(receiver);
            if outcome.is_err() {
                let _ = stop.send(());
                // Preserve the I/O error even if the transport blocks during destruction.
                let _ = complete.send(outcome);
            } else {
                drop(writer);
                let _ = complete.send(outcome);
            }
        });

        (Self { sender }, result)
    }
}

impl io::Write for ThreadedWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.sender
            .send(WriterMessage::Data(buf.to_vec()))
            .map_err(|err| io::Error::new(io::ErrorKind::BrokenPipe, err))?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.sender
            .send(WriterMessage::Flush)
            .map_err(|err| io::Error::new(io::ErrorKind::BrokenPipe, err))?;
        Ok(())
    }
}

fn write_responses(writer: &mut dyn Write, receiver: &Receiver<WriterMessage>) -> io::Result<()> {
    while let Ok(message) = receiver.recv() {
        match message {
            WriterMessage::Data(buffer) => writer.write_all(&buffer)?,
            WriterMessage::Flush => writer.flush()?,
        }
    }
    Ok(())
}

/// Messages that can be sent to the threaded writer.
enum WriterMessage {
    Data(Vec<u8>),
    Flush,
}

/// A writer that can be detached and replaced.
#[derive(Clone)]
struct DetachableWriter {
    inner: Arc<Mutex<Box<dyn io::Write + Send>>>,
}

impl DetachableWriter {
    /// Creates a new detachable writer.
    fn new(writer: Box<dyn io::Write + Send>) -> Self {
        Self {
            inner: Arc::new(Mutex::new(writer)),
        }
    }

    /// Detaches the current writer and replaces it with a sink.
    fn detach(&self) -> Box<dyn io::Write + Send> {
        self.replace(Box::new(io::sink()))
    }

    /// Replaces the current writer with a new one.
    fn replace(&self, writer: Box<dyn io::Write + Send>) -> Box<dyn io::Write + Send> {
        let mut inner = self.inner.lock().unwrap();
        mem::replace(&mut inner, writer)
    }
}

impl io::Write for DetachableWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.lock().unwrap().write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.lock().unwrap().flush()
    }
}

/// Poll for exit so the owning thread can also react to a worker failure.
fn wait_for_child(
    child: &mut dyn Child,
    timeout: Option<Duration>,
    stop: &Receiver<()>,
) -> Result<()> {
    const EXIT_POLL_INTERVAL: Duration = Duration::from_millis(10);
    let start = Instant::now();
    loop {
        if imp::poll_child_exit(child)?.is_some() {
            return Ok(());
        }
        let interval = timeout.map_or(EXIT_POLL_INTERVAL, |limit| {
            limit
                .saturating_sub(start.elapsed())
                .min(EXIT_POLL_INTERVAL)
        });
        let stopped = stop.recv_timeout(interval).is_ok();
        let expired = timeout.filter(|&limit| !stopped && start.elapsed() >= limit);
        if stopped || expired.is_some() {
            // The child may have exited while we waited for a stop request or deadline.
            if imp::poll_child_exit(child)?.is_some() {
                return Ok(());
            }
            // Only this thread reaps the child, so its PID is still reserved here.
            let _ = child.kill();
            child.wait()?;
            return match expired {
                Some(limit) => Err(Error::Timeout { limit }),
                None => Ok(()),
            };
        }
    }
}

#[cfg(test)]
mod tests;
