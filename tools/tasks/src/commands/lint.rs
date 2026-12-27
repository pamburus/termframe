use crate::command::CommandExt;
use anyhow::{Context, Result, ensure};
use std::ffi::OsString;
use std::process::{Command, Stdio};
use std::{env, path::Path};

pub(crate) fn clippy(args: &[OsString]) -> Result<()> {
    Command::new("cargo")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env("RUSTFLAGS", "-Dwarnings")
        .env("CARGO_BUILD_WARNINGS", "deny")
        .args([
            "clippy",
            "--locked",
            "--workspace",
            "--all-targets",
            "--all-features",
        ])
        .args(args)
        .run()
}

pub(crate) fn imports() -> Result<()> {
    for lint in ["unused_qualifications", "clippy::absolute_paths"] {
        Command::new("cargo")
            .args([
                "clippy",
                "--locked",
                "--workspace",
                "--all-targets",
                "--all-features",
                "--",
                "--force-warn",
                lint,
            ])
            .run()?;
    }
    Ok(())
}

pub(crate) fn markdown() -> Result<()> {
    ensure!(
        Path::new(".markdownlint.json").is_file(),
        "missing .markdownlint.json"
    );
    let version = env::var("MARKDOWNLINT_VERSION").context("missing Markdown linter version")?;
    let output = crate::tools::provision::npm()
        .args(["exec", "--prefer-offline", "--yes"])
        .arg(format!("--package=markdownlint-cli2@{version}"))
        .args([
            "--",
            "markdownlint-cli2",
            "*.{md,markdown}",
            "doc/guidelines/*.md",
        ])
        .stderr(Stdio::inherit())
        .output()
        .context("start npm")?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    print!("{stdout}");
    ensure!(output.status.success(), "npm exited with {}", output.status);
    ensure!(
        stdout.lines().any(|line| line
            .strip_prefix("Linting: ")
            .and_then(|summary| summary.split_whitespace().next())
            .and_then(|count| count.parse::<usize>().ok())
            .is_some_and(|count| count > 0)),
        "markdownlint did not report scanning any files"
    );
    Ok(())
}

pub(crate) fn python() -> Result<()> {
    let version = env::var("RUFF_VERSION").context("missing Ruff version")?;
    let files = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--deduplicate",
            "--",
            "scripts/*.py",
            "build/*.py",
        ])
        .read_stdout()?;
    ensure!(!files.is_empty(), "no Python scripts to lint");
    Command::new("uv")
        .args(["run", "--no-project", "--with"])
        .arg(format!("ruff=={version}"))
        .args([
            "--",
            "ruff",
            "check",
            "--isolated",
            "--no-cache",
            "--no-fix",
            "--select",
            "F,E902",
            "--",
        ])
        .args(files.split_terminator('\0'))
        .run()
}
