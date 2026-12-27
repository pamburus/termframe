use crate::{command::CommandExt, python, tools::provision};
use anyhow::{Context, Result};
use std::{
    ffi::OsString,
    process::{Command, Stdio},
};

pub(super) fn previous_tag() -> Result<String> {
    Ok(Command::new("git")
        .args([
            "tag",
            "-l",
            "v*.*.*",
            "--merged",
            "HEAD",
            "--sort=-version:refname",
        ])
        .read_stdout()?
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned())
}

pub(super) fn version() -> Result<String> {
    let metadata: serde_json::Value = serde_json::from_str(
        &Command::new("cargo")
            .args(["metadata", "--format-version", "1"])
            .read_stdout()?,
    )?;
    metadata["packages"]
        .as_array()
        .context("missing Cargo packages")?
        .iter()
        .find(|package| package["name"] == "termframe")
        .and_then(|package| package["version"].as_str())
        .map(str::to_owned)
        .context("missing termframe version")
}

pub(crate) fn bump(args: &[OsString]) -> Result<()> {
    if !Command::new("cargo")
        .args(["set-version", "--help"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?
        .success()
    {
        provision::binstall("cargo-edit")?;
    }
    python::script("scripts/bump-version.py", args)
}

pub(crate) fn show_version() -> Result<()> {
    println!("{}", version()?);
    Ok(())
}

pub(crate) fn show_previous_tag() -> Result<()> {
    println!("{}", previous_tag()?);
    Ok(())
}
