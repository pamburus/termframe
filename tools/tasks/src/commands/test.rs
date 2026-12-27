pub(crate) mod coverage;

use crate::{command::CommandExt, python};
use anyhow::Result;
use std::{env, ffi::OsString, process::Command};

const TEST_SCOPE: &[&str] = &["--workspace", "--all-targets", "--all-features"];

pub(crate) fn nextest(args: &[OsString]) -> Result<()> {
    crate::tools::provision::nextest()?;
    Command::new("cargo")
        .args(["nextest", "run"])
        .args(TEST_SCOPE)
        .args(args)
        .run()
}

pub(crate) fn doctests() -> Result<()> {
    Command::new("cargo")
        .args(["test", "--locked", "--doc", "--workspace"])
        .run()
}

pub(crate) fn scripts() -> Result<()> {
    crate::tools::provision::nextest()?;
    Command::new("cargo")
        .args([
            "nextest",
            "run",
            "--locked",
            "--manifest-path",
            "tools/tasks/Cargo.toml",
        ])
        .run()?;
    python::script("build/test-replay.py", &[])?;
    python::script("build/theme-gallery/test-local-preview.py", &[])?;
    for script in [
        "test-bump-version.py",
        "test-coverage-diff-analysis.py",
        "test-dependency-version.py",
        "test-theme-changes.py",
    ] {
        python::script(&format!("scripts/{script}"), &[])?;
    }
    Command::new("uv")
        .args(["run", "--script", "scripts/test-task-runner.py"])
        .arg(env::current_exe()?)
        .run()
}
