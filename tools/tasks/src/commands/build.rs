use crate::command::CommandExt;
use anyhow::Result;
use std::ffi::OsString;
use std::process::Command;

pub(crate) fn cargo_task(task: &str, args: &[OsString]) -> Result<()> {
    Command::new("cargo").arg(task).args(args).run()
}

pub(crate) fn release(args: &[OsString]) -> Result<()> {
    Command::new("cargo")
        .args(["build", "--locked", "--release"])
        .args(args)
        .run()
}

pub(crate) fn install() -> Result<()> {
    Command::new("cargo")
        .args(["install", "--locked", "--path", "."])
        .run()
}
