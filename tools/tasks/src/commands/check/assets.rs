use crate::{
    command::CommandExt,
    commands::docs::screenshots::{self, Action},
};
use anyhow::{Result, bail};
use std::process::Command;

fn unchanged(paths: &[&str], message: &str) -> Result<()> {
    let mut changed = false;
    for revisions in [&["--cached", "HEAD"][..], &[]] {
        let diff = |option| {
            let mut command = Command::new("git");
            command
                .args(["diff", option])
                .args(revisions)
                .arg("--")
                .args(paths);
            command
        };
        let status = diff("--quiet").status()?;
        match status.code() {
            Some(0) => {}
            Some(1) => {
                diff("--stat").run()?;
                changed = true;
            }
            _ => bail!("git diff exited with {status}"),
        }
    }
    let untracked = Command::new("git")
        .args(["ls-files", "--others", "--exclude-standard", "-z", "--"])
        .args(paths)
        .read_stdout()?;
    for path in untracked.split_terminator('\0') {
        eprintln!("Untracked generated path: {path}");
        changed = true;
    }
    anyhow::ensure!(!changed, "{message}");
    Ok(())
}

pub(crate) fn check() -> Result<()> {
    Command::new("cargo").args(["build", "--workspace"]).run()?;
    unchanged(
        &["assets"],
        "the build changed the assets; build the project and commit the changes under assets",
    )
}

pub(crate) fn check_help() -> Result<()> {
    for mode in ["dark", "light"] {
        screenshots::help(mode, Action::Check)?;
    }
    Ok(())
}

pub(crate) fn check_screenshots() -> Result<()> {
    check_help()?;
    for mode in ["dark", "light"] {
        screenshots::sample(mode, Action::Check)?;
    }
    screenshots::dusk(Action::Check)
}
