//! Runs asciinema with an interactive terminal and consumes its recording through a FIFO.

// std imports
use std::{
    fs::File,
    io::{self, BufReader, Read},
    os::fd::AsFd,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

// third-party imports
use anyhow::{Context, Result, ensure};
use nix::{
    errno::Errno,
    fcntl::{OFlag, open},
    poll::{PollFd, PollFlags, poll},
    sys::{
        signal::{Signal, kill},
        stat::Mode,
        termios::{SetArg, tcgetattr, tcsetattr},
    },
    unistd::{Pid, getpgrp, mkfifo, tcgetpgrp},
};

// local imports
use super::Recorded;
use crate::cast::parse;

/// Longest wait for the start notice once the recording is complete.
const NOTICE_TIMEOUT: Duration = Duration::from_millis(250);

struct CancellablePipe<'a> {
    pipe: &'a mut File,
    child_finished: &'a AtomicBool,
    cancelled: &'a AtomicBool,
    cast: Vec<u8>,
    interrupted: bool,
}

impl Read for CancellablePipe<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            // Keep draining while the recorder shuts down. Once it is
            // reaped, shutdown cannot depend on descendants closing writers.
            if self.child_finished.load(Ordering::Acquire) && self.cancelled.load(Ordering::Relaxed)
            {
                self.interrupted = true;
                return Ok(0);
            }
            match self.pipe.read(buf) {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    let mut fd = [PollFd::new(self.pipe.as_fd(), PollFlags::POLLIN)];
                    // Polling only waits for data; the next read reports any real error.
                    let _ = poll(&mut fd, 25u16);
                }
                result => {
                    let count = *result.as_ref().unwrap_or(&0);
                    self.cast.extend_from_slice(&buf[..count]);
                    return result;
                }
            }
        }
    }
}

/// Runs the recorder and reads its recording, cleaning up before it returns.
pub(super) fn record(
    command: Option<&str>,
    started: impl FnOnce() + Send + 'static,
    cancelled: &AtomicBool,
) -> Result<Recorded> {
    if cancelled.load(Ordering::Relaxed) {
        return Err(cancellation_error().into());
    }
    let directory = tempfile::Builder::new()
        .prefix("termframe-record-")
        .tempdir()
        .context("creating a private recording pipe directory")?;
    let pipe = directory.path().join("recording.cast");
    mkfifo(&pipe, Mode::S_IRUSR | Mode::S_IWUSR).context("creating the recording pipe")?;

    // Keep a writer open until asciinema exits. This lets the reader start before
    // the recorder opens the pipe and still reach EOF if the recorder fails to start.
    let reader = open(
        &pipe,
        OFlag::O_RDONLY | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC,
        Mode::empty(),
    )
    .context("opening the recording pipe for reading")?;
    let keep_open = open(&pipe, OFlag::O_WRONLY | OFlag::O_CLOEXEC, Mode::empty())
        .context("opening the recording pipe for writing")?;

    let mut recorder = Command::new("asciinema");
    recorder.args([
        "record",
        "--output-format",
        "asciicast-v3",
        "--overwrite",
        "--quiet",
    ]);
    if let Some(command) = command {
        recorder.arg("--command").arg(command);
    }
    // Save the controlling terminal before the recorder can switch it to raw mode.
    let stdin = io::stdin();
    let tty = open(
        "/dev/tty",
        OFlag::O_RDWR | OFlag::O_NOCTTY | OFlag::O_CLOEXEC,
        Mode::empty(),
    )
    .ok();
    let terminal = tty.as_ref().map_or_else(|| stdin.as_fd(), AsFd::as_fd);
    let terminal_settings = tcgetattr(terminal).ok();
    let mut child = recorder
        .arg(pipe)
        .spawn()
        .context("could not start asciinema; install asciinema 3 with asciicast v3 support")?;

    // Keep the start notice off the lifecycle thread so that even a full stderr
    // pipe cannot stop the first SIGTERM from cancelling the recorder.
    let notice = thread::Builder::new().spawn(started).ok();

    let restore_terminal = || {
        let Some(settings) = &terminal_settings else {
            return;
        };
        if may_restore_terminal(tcgetpgrp(terminal), getpgrp(), tty.is_some()) {
            let _ = tcsetattr(terminal, SetArg::TCSANOW, settings);
        }
    };

    let child_finished = AtomicBool::new(false);
    let result = thread::scope(|scope| {
        let child_finished = &child_finished;
        let termination = &cancelled;
        let reader = scope.spawn(move || {
            let mut pipe = File::from(reader);
            let mut reader = BufReader::new(CancellablePipe {
                pipe: &mut pipe,
                child_finished,
                cancelled: termination,
                cast: Vec::new(),
                interrupted: false,
            });
            let recording = parse(&mut reader);
            if recording.is_err() {
                // Let asciinema finish the session even if the cast cannot be rendered.
                let _ = io::copy(&mut reader, &mut io::sink());
            }
            let reader = reader.into_inner();
            (recording, reader.cast, reader.interrupted)
        });

        let status = loop {
            if cancelled.load(Ordering::Relaxed) {
                break Err(cancellation_error());
            }
            if let Some(status) = child.try_wait().transpose() {
                break status;
            }
            thread::sleep(Duration::from_millis(25));
        };
        if status.is_err() {
            // Give the recorder a grace period to stop on SIGTERM before killing it.
            let _ = kill(Pid::from_raw(child.id().cast_signed()), Signal::SIGTERM);
            let deadline = Instant::now() + Duration::from_millis(500);
            while Instant::now() < deadline && matches!(child.try_wait(), Ok(None)) {
                thread::sleep(Duration::from_millis(25));
            }
            // Child::kill is a no-op if try_wait already reaped the child.
            let _ = child.kill();
            let _ = child.wait();
        }
        let failed = !status.as_ref().is_ok_and(|status| status.success());
        let cancelled_before_drain = cancelled.load(Ordering::Relaxed);
        child_finished.store(true, Ordering::Release);
        drop(keep_open);
        if failed {
            // Unlink the FIFO even if job control stops restoration. Open readers
            // can still drain buffered data and any remaining writers.
            drop(directory);
            if !cancelled_before_drain {
                // An inherited writer must not delay terminal restoration on failure.
                restore_terminal();
            }
        }
        let (recording, cast, interrupted) = reader.join().expect("the recording reader panicked");
        if failed && cancelled_before_drain {
            restore_terminal();
        }
        let recording = status.context("waiting for asciinema").and_then(|status| {
            if interrupted {
                return Err(cancellation_error()).context("reading the recording from asciinema");
            }
            ensure!(
                status.success(),
                "asciinema recording failed ({status}); asciinema 3 is required"
            );
            recording.context("reading the recording from asciinema")
        });
        Recorded { recording, cast }
    });

    // The notice is best effort: a stalled stderr must not hold up a finished recording.
    let deadline = Instant::now() + NOTICE_TIMEOUT;
    while !cancelled.load(Ordering::Relaxed)
        && notice.as_ref().is_some_and(|notice| !notice.is_finished())
        && Instant::now() < deadline
    {
        thread::sleep(Duration::from_millis(10));
    }
    Ok(result)
}

fn cancellation_error() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "recording cancelled")
}

fn may_restore_terminal(foreground: nix::Result<Pid>, host_group: Pid, controlling: bool) -> bool {
    match foreground {
        Ok(group) => group == host_group,
        // A caller may supply a PTY on stdin without a controlling terminal.
        Err(error) => error == Errno::ENOTTY && !controlling,
    }
}

#[cfg(test)]
mod tests;
