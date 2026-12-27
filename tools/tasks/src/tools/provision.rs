use super::available;
use crate::command::CommandExt;
use anyhow::Result;
use std::process::Command;

pub(crate) fn binstall(package: &str) -> Result<()> {
    if !available("cargo-binstall") {
        Command::new("cargo")
            .args(["install", "cargo-binstall", "--locked"])
            .run()?;
    }
    Command::new("cargo")
        .args(["binstall", package, "--no-confirm"])
        .run()
}

pub(crate) fn nextest() -> Result<()> {
    if !available("cargo-nextest") {
        binstall("cargo-nextest")?;
    }
    Ok(())
}

pub(crate) fn toml(tool: &str) -> Result<Command> {
    if !available(tool) {
        if tool == "taplo" {
            binstall("taplo-cli")?;
        } else {
            let mut command = Command::new("uv");
            command.args([
                "tool",
                "run",
                "--isolated",
                "--from",
                "tombi==1.12.8",
                "tombi",
            ]);
            return Ok(command);
        }
    }
    Ok(Command::new(tool))
}

pub(crate) fn npm() -> Command {
    npm_command(cfg!(windows), super::available_filename)
}

fn npm_command(windows: bool, present: impl Fn(&str) -> bool) -> Command {
    let (node, npm) = if windows {
        ("node.exe", "npm.cmd")
    } else {
        ("node", "npm")
    };
    if present(node) && present(npm) {
        return Command::new(npm);
    }
    let mut command = Command::new("uv");
    command.args([
        "run",
        "--no-project",
        "--with",
        "nodejs-wheel==24.19.0",
        "--",
        "npm",
    ]);
    command
}

#[cfg(test)]
mod tests;
