use crate::command::CommandExt;
use anyhow::{Context, Result};
use std::{env, fs, process::Command};

pub(crate) fn format() -> Result<()> {
    run_tool("tombi", "format")
}

pub(crate) fn check_tombi() -> Result<()> {
    run_tool("tombi", "lint")
}

pub(crate) fn check_taplo() -> Result<()> {
    run_tool("taplo", "check")
}

fn run_tool(tool: &str, operation: &str) -> Result<()> {
    let files = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--deduplicate",
            "--",
            ":(top,glob)**/*.toml",
        ])
        .read_stdout()?;
    let root = env::current_dir()?;
    // Budget for paths and their quoting on Windows, and argv plus environment on Unix.
    let limit = if cfg!(windows) { 24_000 } else { 64_000 };
    let mut batch = Vec::new();
    let mut size = 0;
    let invoke = |paths: &[String]| {
        let mut command = Command::new(tool);
        if tool == "taplo" {
            command.env("RUST_LOG", "warn");
        }
        command.arg(operation).arg("--").args(paths).run()
    };
    for relative in files.split_terminator('\0') {
        let path = root.join(relative);
        match fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error).with_context(|| format!("inspect {}", path.display())),
        }
        // Tombi expands relative patterns but can silently skip escaped absolute patterns.
        let input = if tool == "tombi" {
            relative
        } else {
            path.to_str().context("TOML path must be UTF-8")?
        };
        let pattern = glob::Pattern::escape(input);
        let length = pattern.encode_utf16().count() + 3;
        if size + length > limit && !batch.is_empty() {
            invoke(&batch)?;
            batch.clear();
            size = 0;
        }
        batch.push(pattern);
        size += length;
    }
    if !batch.is_empty() {
        invoke(&batch)?;
    }
    Ok(())
}
