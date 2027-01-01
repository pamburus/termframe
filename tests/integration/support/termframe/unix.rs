//! Settings and runs of a [`Termframe`] command that need Unix: recordings, and commands run in a given directory.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

use nix::{
    sys::signal::{Signal, killpg},
    unistd::Pid,
};

use super::Termframe;

impl Termframe {
    /// Use the ordinary logger even when the test runner enables debugging.
    pub fn default_logging(mut self) -> Self {
        self.command.env_remove("TERMFRAME_DEBUG_LOG");
        self
    }

    /// Runs the command in the directory at `path`.
    pub fn current_dir(mut self, path: impl AsRef<Path>) -> Self {
        self.command.current_dir(path);
        self
    }

    /// Turns the command into a recording run.
    pub fn recording(self) -> Recording {
        Recording::new(self.command)
    }
}

/// A `termframe` recording run, bounded in time, so that tests of blocking recorder I/O cannot hang.
pub struct Recording {
    command: Command,
    stderr: Option<Stdio>,
}

impl Recording {
    /// Runs the fixture in a new session without a controlling terminal.
    pub fn new(mut command: Command) -> Self {
        command.stdin(Stdio::null());
        // setsid is async-signal-safe and also creates the group used for timeout cleanup.
        unsafe {
            command.pre_exec(|| {
                if nix::libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Self {
            command,
            stderr: None,
        }
    }

    /// Sends the standard error of the run to `stderr` instead of capturing it.
    pub fn stderr(mut self, stderr: impl Into<Stdio>) -> Self {
        self.stderr = Some(stderr.into());
        self
    }

    /// Runs the recording and cleans up the fake recorder on timeout.
    pub fn run(self) -> Output {
        self.run_with(|_| {})
    }

    /// Runs the recording, calling `on_poll` with the process id while it runs.
    pub fn run_with(mut self, mut on_poll: impl FnMut(u32)) -> Output {
        let mut stdout = tempfile::tempfile().unwrap();
        let mut stderr = tempfile::tempfile().unwrap();
        let mut child = self
            .command
            .stdout(stdout.try_clone().unwrap())
            .stderr(
                self.stderr
                    .take()
                    .unwrap_or_else(|| stderr.try_clone().unwrap().into()),
            )
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if Instant::now() >= deadline {
                let _ = killpg(
                    Pid::from_raw(child.id().try_into().unwrap()),
                    Signal::SIGKILL,
                );
                child.wait().unwrap();
                panic!("termframe recording timed out");
            }
            on_poll(child.id());
            thread::sleep(Duration::from_millis(10));
        };

        let read_output = |file: &mut File| {
            file.seek(SeekFrom::Start(0)).unwrap();
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).unwrap();
            bytes
        };
        Output {
            status,
            stdout: read_output(&mut stdout),
            stderr: read_output(&mut stderr),
        }
    }
}

impl Termframe {
    /// Runs with an open terminal as standard input and checks for success.
    pub fn interactive_stdout(mut self) -> String {
        let pty = nix::pty::openpty(None, None).unwrap();
        self.command.stdin(Stdio::from(pty.slave));
        let mut master = File::from(pty.master);
        // A regression that reads from the terminal should see EOF instead of hanging.
        master.write_all(b"\x04").unwrap();
        let output = self.stdout();
        drop(master);
        output
    }
}

/// Keep the reader alive without draining it to block writes to the pipe.
pub fn full_pipe() -> (File, File) {
    use nix::{
        fcntl::{FcntlArg, OFlag, fcntl},
        unistd::pipe,
    };

    let (reader, writer) = pipe().unwrap();
    fcntl(&writer, FcntlArg::F_SETFL(OFlag::O_NONBLOCK)).unwrap();
    let mut stderr = File::from(writer);
    while stderr.write(&[0; 4096]).is_ok() {}
    while stderr.write(&[0]).is_ok() {}
    fcntl(&stderr, FcntlArg::F_SETFL(OFlag::empty())).unwrap();

    (File::from(reader), stderr)
}
