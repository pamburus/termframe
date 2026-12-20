use crate::command::CommandExt;
use anyhow::Result;
use std::{ffi::OsString, process::Command};

pub(crate) fn script(script: &str, args: &[OsString]) -> Result<()> {
    Command::new("uv")
        .args(["run", "--script", script])
        .args(args)
        .run()
}
