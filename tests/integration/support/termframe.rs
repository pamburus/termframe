use std::{
    ffi::{OsStr, OsString},
    fs::File,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

/// Calls `apply` with each change to the environment of the tests that isolates `termframe` from it,
/// for commands that are not run through [`Termframe`]: a value of `None` removes the variable.
///
/// See [`Termframe::new`] for what is removed and why.
pub fn isolate_environment(mut apply: impl FnMut(OsString, Option<OsString>)) {
    for (name, _) in std::env::vars_os() {
        // Names of environment variables are not case-sensitive on Windows.
        let upper = name.to_string_lossy().to_ascii_uppercase();
        if upper.starts_with("TERMFRAME_") && !upper.starts_with("TERMFRAME_DEBUG_LOG") {
            apply(name, None);
        }
    }
    apply("RUST_LOG_STYLE".into(), None);
    apply("CLICOLOR_FORCE".into(), None);
    // Themes and window styles in the user's configuration directory would replace the bundled ones.
    // A directory that doesn't exist hides them on Unix; Windows doesn't take the directory from the environment.
    apply(
        "XDG_CONFIG_HOME".into(),
        Some(
            Path::new(env!("CARGO_TARGET_TMPDIR"))
                .join("no-user-config")
                .into(),
        ),
    );
}

/// A `termframe` command that uses only the bundled configuration and is isolated from the environment of the tests.
pub struct Termframe {
    command: Command,
    #[cfg(unix)]
    stderr: Option<Stdio>,
}

impl Termframe {
    /// Constructs a command that runs `termframe` with `args`, reading an empty standard input.
    ///
    /// The `TERMFRAME_*` environment variables are removed, so settings in the environment of the tests do not apply,
    /// except `TERMFRAME_DEBUG_LOG*`, so its debug log can be turned on to see why a test fails.
    /// `RUST_LOG_STYLE` and `CLICOLOR_FORCE` are removed too, so the log has no color codes in it.
    /// On Unix, the themes and window styles in the user's configuration directory are hidden as well.
    pub fn new<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut command = Command::new(env!("CARGO_BIN_EXE_termframe"));
        isolate_environment(|name, value| match value {
            Some(value) => {
                command.env(name, value);
            }
            None => {
                command.env_remove(name);
            }
        });
        command
            .args(["--config", "-"])
            .args(args)
            .stdin(Stdio::null());
        Self {
            command,
            #[cfg(unix)]
            stderr: None,
        }
    }

    /// Reads the standard input from the file at `path`, relative to the root of the repository.
    pub fn stdin_file(mut self, path: impl AsRef<Path>) -> Self {
        self.command.stdin(File::open(repo_file(path)).unwrap());
        self
    }

    /// Sets an environment variable for the command.
    pub fn env(mut self, name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.command.env(name, value);
        self
    }

    /// Runs the command to completion and returns its output.
    ///
    /// What it writes to its standard error is printed as output of the test that ran it,
    /// which the test harness shows only if the test fails.
    pub fn run(mut self) -> Output {
        let output = self.command.output().unwrap();
        if !output.stderr.is_empty() {
            eprint!(
                "termframe wrote to its standard error:\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        output
    }

    /// Sends the standard error of a recording run to `stderr` instead of capturing it.
    #[cfg(unix)]
    pub fn stderr(mut self, stderr: impl Into<Stdio>) -> Self {
        self.stderr = Some(stderr.into());
        self
    }

    /// Bounds tests that exercise blocking recorder I/O and cleans up the fake recorder on timeout.
    #[cfg(unix)]
    pub fn run_recording(self) -> Output {
        self.run_recording_with(|_| {})
    }

    #[cfg(unix)]
    pub fn run_recording_with(mut self, mut on_poll: impl FnMut(u32)) -> Output {
        use std::{
            io::{Read, Seek, SeekFrom},
            os::unix::process::CommandExt,
            thread,
            time::{Duration, Instant},
        };

        use nix::{
            sys::signal::{Signal, killpg},
            unistd::Pid,
        };

        let mut stdout = tempfile::tempfile().unwrap();
        let mut stderr = tempfile::tempfile().unwrap();
        let mut child = self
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

    /// Runs the command, checks that it succeeds and returns its standard output and standard error.
    pub fn success(self) -> (String, String) {
        let output = self.run();
        assert!(
            output.status.success(),
            "termframe failed with {}",
            output.status
        );
        (
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    }

    /// Runs the command, checks that it succeeds and returns its standard output.
    pub fn stdout(self) -> String {
        self.success().0
    }

    /// Runs the command, checks that it fails and returns its standard error.
    pub fn error(self) -> String {
        let output = self.run();
        assert!(!output.status.success(), "termframe succeeded");
        String::from_utf8(output.stderr).unwrap()
    }
}

/// Returns the path of a file relative to the root of the repository.
pub fn repo_file(path: impl AsRef<Path>) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

/// Returns whether `output` has a line that is exactly `line`.
pub fn has_line(output: &str, line: &str) -> bool {
    output.lines().any(|l| l == line)
}
