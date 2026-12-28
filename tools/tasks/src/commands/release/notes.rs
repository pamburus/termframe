use super::version::version;
use crate::command::CommandExt;
use anyhow::{Context, Result};
use std::{
    io::Write,
    process::{Command, Stdio},
};

pub(crate) fn changes(since: &str) -> Result<()> {
    let token = Command::new("gh").args(["auth", "token"]).read_stdout()?;
    let markdown = Command::new("uv")
        .args(["run", "--script", "build/ci/release-notes.py"])
        .env("GITHUB_REPO", "pamburus/termframe")
        .env("GITHUB_TOKEN", token.trim_end())
        .args(["--preview", since, &format!("v{}", version()?)])
        .read_stdout()?;
    let mut bat = Command::new("bat")
        .args(["-l", "md", "--paging=never"])
        .stdin(Stdio::piped())
        .spawn()?;
    let written = bat
        .stdin
        .take()
        .context("missing bat input")?
        .write_all(markdown.as_bytes());
    let status = bat.wait()?;
    anyhow::ensure!(status.success(), "bat exited with {status}");
    written?;
    Ok(())
}
