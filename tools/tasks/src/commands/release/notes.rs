use super::version::{previous_tag, version};
use crate::command::CommandExt;
use anyhow::{Context, Result};
use std::{
    io::Write,
    process::{Command, Stdio},
};

pub(crate) fn changes(since: &str) -> Result<()> {
    let since = if since == "auto" {
        previous_tag()?
    } else {
        since.to_owned()
    };
    anyhow::ensure!(!since.is_empty(), "no previous release tag");
    let token = Command::new("gh").args(["auth", "token"]).read_stdout()?;
    let markdown = Command::new("git-cliff")
        .env("GITHUB_REPO", "pamburus/termframe")
        .env("GITHUB_TOKEN", token.trim_end())
        .args([
            "--tag",
            &format!("v{}", version()?),
            &format!("{since}..HEAD"),
        ])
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
