use std::{
    ffi::OsStr,
    fs::File,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

/// A `termframe` command that uses only the bundled configuration and is isolated from the environment of the tests.
pub struct Termframe {
    command: Command,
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
        for (name, _) in std::env::vars_os() {
            // Names of environment variables are not case-sensitive on Windows.
            let upper = name.to_string_lossy().to_ascii_uppercase();
            if upper.starts_with("TERMFRAME_") && !upper.starts_with("TERMFRAME_DEBUG_LOG") {
                command.env_remove(name);
            }
        }
        command.env_remove("RUST_LOG_STYLE");
        command.env_remove("CLICOLOR_FORCE");
        // Themes and window styles in the user's configuration directory would replace the bundled ones.
        // A directory that doesn't exist hides them on Unix; Windows doesn't take the directory from the environment.
        command.env(
            "XDG_CONFIG_HOME",
            Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-user-config"),
        );
        command
            .args(["--config", "-"])
            .args(args)
            .stdin(Stdio::null());
        Self { command }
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
