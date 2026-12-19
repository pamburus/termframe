//! Settings and runs of a [`Termframe`] command that need Unix: recordings, and commands run in a given directory.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    os::unix::process::CommandExt,
    path::Path,
    process::{Output, Stdio},
    thread,
    time::{Duration, Instant},
};

use nix::{
    sys::signal::{Signal, killpg},
    unistd::Pid,
};

use super::Termframe;

impl Termframe {
    /// Runs the command in the directory at `path`.
    pub fn current_dir(mut self, path: impl AsRef<Path>) -> Self {
        self.command.current_dir(path);
        self
    }

    /// Turns the command into a recording run.
    pub fn recording(self) -> Recording {
        Recording {
            command: self,
            stderr: None,
        }
    }
}

/// A `termframe` recording run, bounded in time, so that tests of blocking recorder I/O cannot hang.
pub struct Recording {
    command: Termframe,
    stderr: Option<Stdio>,
}

impl Recording {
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
            .command
            .process_group(0)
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
