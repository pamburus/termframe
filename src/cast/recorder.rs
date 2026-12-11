//! Runs asciinema with an interactive terminal and consumes its recording through a FIFO.

use std::path::Path;
#[cfg(unix)]
use std::{
    fs::File,
    io::{self, BufReader, Read, Write},
    os::fd::AsFd,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;
#[cfg(unix)]
use anyhow::{Context, ensure};
#[cfg(unix)]
use nix::{
    fcntl::{OFlag, open},
    poll::{PollFd, PollFlags, poll},
    sys::{
        signal::{Signal, kill},
        stat::Mode,
        termios::{SetArg, tcgetattr, tcsetattr},
    },
    unistd::{Pid, mkfifo},
};

use super::Recording;

/// Longest wait for the start notice once the recording is complete.
#[cfg(unix)]
const NOTICE_TIMEOUT: Duration = Duration::from_millis(250);

/// A session recorded by asciinema, with the cast as it was written.
pub struct Recorded {
    /// The parsed recording, or why the session did not produce one.
    pub recording: Result<Recording>,
    /// The asciicast text, kept so the session is not lost if rendering fails.
    pub cast: Vec<u8>,
}

#[cfg(unix)]
struct CancellablePipe<'a> {
    pipe: &'a mut File,
    child_finished: &'a AtomicBool,
    terminated: &'a AtomicBool,
    cast: Vec<u8>,
}

#[cfg(unix)]
impl Read for CancellablePipe<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            // Keep draining while the recorder handles SIGTERM. Once it is
            // reaped, shutdown cannot depend on descendants closing writers.
            if self.child_finished.load(Ordering::Acquire)
                && self.terminated.load(Ordering::Relaxed)
            {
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

/// Records an interactive terminal session as asciicast v3.
#[cfg(unix)]
pub(crate) fn record(command: Option<&str>, output: Option<&Path>) -> Result<Recorded> {
    let terminated = Arc::new(AtomicBool::new(false));
    let finished = Arc::new(AtomicBool::new(false));
    // While recording and its cleanup run, any number of SIGTERMs only cancel the
    // recording. The flag is set before the default action checks `finished`, so a
    // signal either takes the default action or is seen by the check below.
    signal_hook::flag::register(signal_hook::consts::SIGTERM, Arc::clone(&terminated))
        .context("installing the recording termination handler")?;
    signal_hook::flag::register_conditional_default(
        signal_hook::consts::SIGTERM,
        Arc::clone(&finished),
    )
    .context("installing the fallback termination handler")?;
    let result = {
        let _finish = scopeguard::guard(&finished, |finished| {
            finished.store(true, Ordering::SeqCst);
        });
        session(command, output, &terminated)
    };
    if terminated.load(Ordering::SeqCst) {
        // Finish signal termination after cleanup without writing to stderr again.
        signal_hook::low_level::emulate_default_handler(signal_hook::consts::SIGTERM)
            .context("restoring SIGTERM termination")?;
    }
    result
}

/// Runs the recorder and reads its recording, cleaning up before it returns.
#[cfg(unix)]
fn session(
    command: Option<&str>,
    output: Option<&Path>,
    terminated: &AtomicBool,
) -> Result<Recorded> {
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

    // Keep status writes off the lifecycle thread so even a full stderr pipe
    // cannot stop the first SIGTERM from cancelling the recorder.
    let output = output.map_or_else(|| "stdout".into(), |path| path.display().to_string());
    let instructions = if command.is_some() {
        "The SVG will be rendered when the command exits"
    } else {
        "The SVG will be rendered when the session ends; in a shell, press Ctrl+D or type 'exit'"
    };
    let announcement = thread::Builder::new()
        .spawn(move || {
            let _ = writeln!(
                io::stderr().lock(),
                "::: Started termframe recording session with asciinema\n::: SVG output: {output}\n::: {instructions}"
            );
        })
        .ok();

    let child_finished = AtomicBool::new(false);
    let result = thread::scope(|scope| {
        let child_finished = &child_finished;
        let termination = &terminated;
        let reader = scope.spawn(move || {
            let mut pipe = File::from(reader);
            let mut reader = BufReader::new(CancellablePipe {
                pipe: &mut pipe,
                child_finished,
                terminated: termination,
                cast: Vec::new(),
            });
            let recording = super::parse(&mut reader);
            if recording.is_err() {
                // Let asciinema finish the session even if the cast cannot be rendered.
                let _ = io::copy(&mut reader, &mut io::sink());
            }
            (recording, reader.into_inner().cast)
        });

        let status = loop {
            if terminated.load(Ordering::Relaxed) {
                break Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "recording terminated by SIGTERM",
                ));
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
        if !status.as_ref().is_ok_and(|status| status.success())
            && let Some(settings) = terminal_settings
        {
            let _ = tcsetattr(terminal, SetArg::TCSANOW, &settings);
        }
        child_finished.store(true, Ordering::Release);
        drop(keep_open);
        let (recording, cast) = reader.join().expect("the recording reader panicked");
        let recording = status.context("waiting for asciinema").and_then(|status| {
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
    while !terminated.load(Ordering::Relaxed)
        && announcement
            .as_ref()
            .is_some_and(|notice| !notice.is_finished())
        && Instant::now() < deadline
    {
        thread::sleep(Duration::from_millis(10));
    }
    Ok(result)
}

/// Reports the platform requirement when recording is unavailable.
#[cfg(not(unix))]
pub(crate) fn record(_command: Option<&str>, _output: Option<&Path>) -> Result<Recorded> {
    anyhow::bail!("--record requires Unix and asciinema 3")
}
