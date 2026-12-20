use crate::command::CommandExt;
use anyhow::{Context, Result, ensure};
use std::{env, fs, process::Command};

pub(crate) fn format() -> Result<()> {
    run_tool("tombi", "format")
}

pub(crate) fn check_tombi() -> Result<()> {
    ensure!(
        fs::metadata("tombi.toml").is_ok_and(|metadata| metadata.is_file()),
        "missing tombi.toml"
    );
    run_tool("tombi", "lint")
}

pub(crate) fn check_taplo() -> Result<()> {
    ensure!(
        fs::metadata(".taplo.toml").is_ok_and(|metadata| metadata.is_file()),
        "missing .taplo.toml"
    );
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
    let mut has_inputs = false;
    let invoke = |paths: &[String]| {
        let mut command = Command::new(tool);
        if tool == "taplo" {
            command.env("RUST_LOG", "info").args([
                "check",
                "--config",
                ".taplo.toml",
                "--colors",
                "never",
            ]);
        } else {
            command.arg(operation);
        }
        command.arg("--").args(paths);
        if operation == "format" {
            return command.run();
        }
        let output = command
            .output()
            .with_context(|| format!("start {command:?}"))?;
        print!("{}", String::from_utf8_lossy(&output.stdout));
        let stderr = String::from_utf8_lossy(&output.stderr);
        let mut scanned = false;
        let mut invalid_config = false;
        for line in stderr.lines() {
            if tool == "taplo" {
                invalid_config |= line.contains("taplo:load_config: invalid configuration file");
                if let Some((summary, files)) = line.split_once(" files=[")
                    && summary.contains("taplo:lint_files:collect_files: found files")
                {
                    scanned |= files.starts_with('"');
                    eprintln!("{summary}");
                    continue;
                }
            } else if let Some((count, summary)) = line.split_once(' ') {
                scanned |= matches!(
                    summary,
                    "file linted successfully" | "files linted successfully"
                ) && count.parse::<usize>().is_ok_and(|count| count > 0);
            }
            eprintln!("{line}");
        }
        ensure!(
            output.status.success(),
            "{tool} exited with {}",
            output.status
        );
        ensure!(!invalid_config, "{tool} rejected its configuration");
        ensure!(scanned, "{tool} did not report scanning any files");
        Ok(())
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
        has_inputs = true;
        size += length;
    }
    ensure!(operation == "format" || has_inputs, "no TOML files to scan");
    if !batch.is_empty() {
        invoke(&batch)?;
    }
    Ok(())
}
