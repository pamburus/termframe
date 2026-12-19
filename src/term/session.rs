use std::{
    io::{self, BufReader, BufWriter, Write},
    mem,
    panic::{self, AssertUnwindSafe},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Sender, channel},
    },
    thread,
    time::Duration,
};

use anyhow::{Result, anyhow};
use portable_pty::{Child, ChildKiller, CommandBuilder, PtySize, native_pty_system};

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
    let killer = child.clone_killer();

    let writer = ThreadedWriter::new(Box::new(writer));
    let writer = DetachableWriter::new(Box::new(BufWriter::new(writer)));

    let exited = &AtomicBool::new(false);
    thread::scope(|s| {
        let mut wr = writer.clone();
        let feed_killer = child.clone_killer();
        let thread =
            s.spawn(move || stop_on_failure(feed_killer, exited, || feed(reader, &mut wr)));

        finish(
            || {
                let status = with_timeout(timeout, killer, s, || {
                    let status = child.wait();
                    exited.store(true, Ordering::SeqCst);
                    status
                });

                log::debug!("drop writer");
                let flushed = writer.detach().flush();
                log::debug!("drop child");
                drop(child);
                (status, flushed)
            },
            || {
                log::debug!("drop pty pair");
                // Release our slave handle so the reader can finish once all slave holders close.
                drop(pair);
            },
            thread,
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
    wait_and_flush: impl FnOnce() -> (io::Result<portable_pty::ExitStatus>, io::Result<()>),
    release: impl FnOnce(),
    processing: thread::ScopedJoinHandle<'_, Result<()>>,
) -> Result<()> {
    let (status, flushed) = wait_and_flush();
    release();
    log::debug!("join processing thread");
    let processed = processing
        .join()
        .expect("output processing panics are caught");
    status?;
    flushed?;
    processed
}

/// A writer that sends data to a separate thread for writing.
struct ThreadedWriter {
    sender: Sender<WriterMessage>,
}

impl ThreadedWriter {
    /// Creates a new threaded writer.
    fn new(mut writer: Box<dyn io::Write + Send>) -> Self {
        let (sender, receiver) = channel::<WriterMessage>();

        std::thread::spawn(move || {
            while let Ok(msg) = receiver.recv() {
                match msg {
                    WriterMessage::Data(buf) => {
                        if writer.write(&buf).is_err() {
                            break;
                        }
                    }
                    WriterMessage::Flush => {
                        if writer.flush().is_err() {
                            break;
                        }
                    }
                }
            }
            drop(receiver);
        });

        Self { sender }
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

/// Runs output processing and stops the program if processing fails or panics,
/// so that waiting for the program does not hang.
///
/// Once the program has exited and been reaped, its process id may belong to
/// another process, so `exited` must be set as soon as the wait returns, and no
/// signal is sent after that.
fn stop_on_failure(
    mut killer: Box<dyn ChildKiller + Send + Sync>,
    exited: &AtomicBool,
    process: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let result = panic::catch_unwind(AssertUnwindSafe(process))
        .unwrap_or_else(|_| Err(anyhow!("terminal output processing panicked")));
    if let Err(err) = &result {
        log::debug!("output processing failed: {err:#}");
        if !exited.load(Ordering::SeqCst) {
            let _ = killer.kill();
        }
    }
    result
}

fn with_timeout<'scope, R, F>(
    timeout: Option<Duration>,
    mut killer: Box<dyn ChildKiller + Send + Sync>,
    s: &'scope thread::Scope<'scope, '_>,
    f: F,
) -> R
where
    F: FnOnce() -> R,
{
    if let Some(timeout) = timeout {
        let t = s.spawn(move || {
            thread::park_timeout(timeout);
            let _ = killer.kill();
        });
        let result = f();
        log::debug!("unpark timeout thread");
        t.thread().unpark();
        log::debug!("join timeout thread");
        t.join().unwrap();
        log::debug!("done");
        result
    } else {
        f()
    }
}

#[cfg(test)]
mod tests;
