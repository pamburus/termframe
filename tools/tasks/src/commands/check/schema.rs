use crate::command::CommandExt;
use anyhow::Result;
use std::process::Command;

pub(crate) fn check_generated() -> Result<()> {
    Command::new("cargo")
        .args(["run", "--locked", "-p", "generate-schemas", "--", "--check"])
        .run()
}
