use crate::{command::CommandExt, tools::rust::nightly_rustfmt};
use anyhow::Result;
use std::process::Command;

pub(crate) fn format(check: bool) -> Result<()> {
    let toolchain = format!("+{}", nightly_rustfmt()?);
    let mut command = Command::new("cargo");
    command.args([&toolchain, "fmt", "--all"]);
    let mut runner = Command::new("cargo");
    runner.args([
        &toolchain,
        "fmt",
        "--manifest-path",
        "tools/tasks/Cargo.toml",
    ]);
    if check {
        command.arg("--check");
        runner.arg("--check");
    }
    command.run()?;
    runner.run()
}
