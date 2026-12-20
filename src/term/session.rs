use std::{
    io::{self, BufReader, BufWriter, Write},
    mem,
    panic::{self, AssertUnwindSafe},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Result, anyhow};
use portable_pty::{Child, CommandBuilder, ExitStatus, PtySize, native_pty_system};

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

    // Create a PTY pair using portable-pty.
    let pty = native_pty_system();
    let pair = pty.openpty(PtySize {
        cols,
        rows,
        pixel_width: 0,
        pixel_height: 0,
    })?;

    let reader = BufReader::new(pair.master.try_clone_reader()?);
    let mut child = pair.slave.spawn_command(cmd)?;
    let writer = acquire_writer(child.as_mut(), || pair.master.take_writer())?;
    let (stop, stop_requested) = channel();
    let (writer, response_result) = ThreadedWriter::new(writer, stop.clone());
    let writer = DetachableWriter::new(Box::new(BufWriter::new(writer)));

    thread::scope(|s| {
        let mut wr = writer.clone();
        let feed_stop = stop.clone();
        let thread = s.spawn(move || {
            let result = panic::catch_unwind(AssertUnwindSafe(|| feed(reader, &mut wr)))
                .unwrap_or_else(|_| Err(anyhow!("terminal output processing panicked")));
            if let Err(error) = &result {
                log::debug!("output processing failed: {error:#}");
                let _ = feed_stop.send(());
            }
            result
        });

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
            || {
                log::debug!("drop pty pair");
                // Release our slave handle so the reader can finish once all slave holders close.
                drop(pair);
            },
            thread,
            response_result,
            RESPONSE_SHUTDOWN_TIMEOUT,
        )
    })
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
    wait_and_flush: impl FnOnce() -> io::Result<portable_pty::ExitStatus>,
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
    status?;
    // The transport may still be blocked in a write, even after output processing finishes.
    // Give the worker time to drain the queue without joining it indefinitely.
    match response_result.recv_timeout(response_timeout) {
        Ok(result) => {
            result?;
            processed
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
) -> io::Result<ExitStatus> {
    const EXIT_POLL_INTERVAL: Duration = Duration::from_millis(10);
    let start = Instant::now();
    loop {
        if let Some(status) = poll_child_exit(child)? {
            return Ok(status);
        }
        let interval = timeout.map_or(EXIT_POLL_INTERVAL, |limit| {
            limit
                .saturating_sub(start.elapsed())
                .min(EXIT_POLL_INTERVAL)
        });
        if stop.recv_timeout(interval).is_ok()
            || timeout.is_some_and(|limit| start.elapsed() >= limit)
        {
            // Only this thread reaps the child, so its PID is still reserved here.
            let _ = child.kill();
            return child.wait();
        }
    }
}

#[cfg(not(windows))]
fn poll_child_exit(child: &mut dyn Child) -> io::Result<Option<ExitStatus>> {
    child.try_wait()
}

#[cfg(windows)]
fn poll_child_exit(child: &mut dyn Child) -> io::Result<Option<ExitStatus>> {
    use windows_sys::Win32::{
        Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::Threading::WaitForSingleObject,
    };

    let Some(handle) = child.as_raw_handle() else {
        return child.try_wait();
    };
    // The child owns the process handle throughout this call. A zero timeout polls its
    // signaled state without interpreting the exit code (which can be STILL_ACTIVE).
    match unsafe { WaitForSingleObject(handle, 0) } {
        WAIT_OBJECT_0 => child.wait().map(Some),
        WAIT_TIMEOUT => Ok(None),
        _ => Err(io::Error::last_os_error()),
    }
}

#[cfg(test)]
mod tests;
