pub(crate) mod notes;
pub(crate) mod version;

use crate::command::CommandExt;
use anyhow::Result;
use std::process::Command;

pub(crate) fn publish() -> Result<()> {
    let branch = Command::new("git")
        .args(["branch", "--show-current"])
        .read_stdout()?;
    Command::new("gh")
        .args([
            "workflow",
            "run",
            "-R",
            "pamburus/termframe",
            "release.yml",
            "--ref",
            branch.trim_end(),
        ])
        .run()
}
