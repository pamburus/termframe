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
    apply(
        "TERMFRAME_CONFIG_DIR".into(),
        Some(
            Path::new(env!("CARGO_TARGET_TMPDIR"))
                .join("no-user-config")
                .into(),
        ),
    );
}

/// A `termframe` command that uses the bundled configuration with local fonts and is isolated from the environment of the tests.
pub struct Termframe {
    command: Command,
}

impl Termframe {
    /// Constructs a command that runs `termframe` with `args`, reading an empty standard input.
    ///
    /// The `TERMFRAME_*` environment variables are removed, so settings in the environment of the tests do not apply,
    /// except `TERMFRAME_DEBUG_LOG*`, so its debug log can be turned on to see why a test fails.
    /// `RUST_LOG_STYLE` and `CLICOLOR_FORCE` are removed too, so the log has no color codes in it.
    /// The themes and window styles in the user's configuration directory are hidden as well.
    pub fn new<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut cmd = Self::with_default_config();
        cmd.command
            .args(["--config", "-", "--config"])
            .arg(repo_file("assets/test/input/fonts/offline.toml"))
            .args(args);
        cmd
    }

    /// Keep the default search order to exercise user configuration discovery.
    pub fn with_default_config() -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_termframe"));
        isolate_environment(|name, value| match value {
            Some(value) => {
                command.env(name, value);
            }
            None => {
                command.env_remove(name);
            }
        });
        command.stdin(Stdio::null());
        Self { command }
    }

    /// Reads the standard input from the file at `path`, relative to the root of the repository.
    pub fn stdin_file(self, path: impl AsRef<Path>) -> Self {
        self.stdin(File::open(repo_file(path)).unwrap())
    }

    /// Supplies an input stream to the command.
    pub fn stdin(mut self, stdin: impl Into<Stdio>) -> Self {
        self.command.stdin(stdin);
        self
    }

    /// Appends an argument to the command.
    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.command.arg(arg);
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

// Recording and the commands that tests run need Unix.
#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::{Recording, full_pipe};
