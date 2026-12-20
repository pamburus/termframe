use crate::command::CommandExt;
use anyhow::{Context, Result};
use std::process::{Command, Stdio};

pub(crate) fn nightly_rustfmt() -> Result<String> {
    let show = Command::new("rustup").arg("show").read_stdout()?;
    let host = show
        .lines()
        .find_map(|line| line.strip_prefix("Default host: "))
        .context("missing rustup default host")?;
    let rolling = format!("nightly-{host}");
    let suffix = format!("-{host}");
    let list = Command::new("rustup")
        .args(["toolchain", "list"])
        .read_stdout()?;
    let mut candidates: Vec<_> = list
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| {
            *name == rolling
                || name
                    .strip_prefix("nightly-")
                    .and_then(|rest| rest.strip_suffix(&suffix))
                    .is_some_and(|date| date.len() == 10)
        })
        .collect();
    // Prefer a ready rolling nightly, then the newest ready dated nightly.
    candidates.sort_unstable_by_key(|name| (*name != rolling, std::cmp::Reverse(*name)));
    for toolchain in &candidates {
        if Command::new("rustup")
            .args(["which", "--toolchain", toolchain, "rustfmt"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?
            .success()
        {
            return Ok((*toolchain).to_owned());
        }
    }
    let toolchain = match candidates.first() {
        Some(toolchain) => *toolchain,
        None => {
            Command::new("rustup")
                .args(["toolchain", "install", "nightly", "--component", "rustfmt"])
                .run()?;
            return Ok(rolling);
        }
    };
    Command::new("rustup")
        .args(["component", "add", "--toolchain", toolchain, "rustfmt"])
        .run()?;
    Ok(toolchain.to_owned())
}
