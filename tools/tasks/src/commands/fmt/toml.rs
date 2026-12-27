use crate::command::CommandExt;
use anyhow::{Context, Result, ensure};
use glob::Pattern;
use serde::Deserialize;
use std::{env, fs, path::Path, process::Command};
use url::Url;

pub(crate) fn format() -> Result<()> {
    run_batches("format", None, &inputs()?)
}

pub(crate) fn check_tombi() -> Result<()> {
    ensure!(
        fs::metadata("tombi.toml").is_ok_and(|metadata| metadata.is_file()),
        "missing tombi.toml"
    );
    run_batches("lint", None, &inputs()?)
}

pub(crate) fn check_taplo() -> Result<()> {
    ensure!(
        fs::metadata(".taplo.toml").is_ok_and(|metadata| metadata.is_file()),
        "missing .taplo.toml"
    );
    let config: Config = toml::from_str(&fs::read_to_string("tombi.toml")?)?;
    ensure!(!config.schemas.is_empty(), "no schemas in tombi.toml");
    let files = inputs()?;
    let mut unmapped = files.clone();
    for schema in config.schemas {
        ensure!(
            !schema.include.is_empty(),
            "no patterns for {}",
            schema.path
        );
        let mut matched = Vec::new();
        for pattern in schema.include {
            let glob = Pattern::new(&pattern)?;
            let before = matched.len();
            matched.extend(files.iter().filter(|file| glob.matches(file)).cloned());
            ensure!(matched.len() > before, "no files match {pattern}");
            unmapped.retain(|file| !glob.matches(file));
        }
        matched.sort();
        matched.dedup();
        check_schema(Path::new(&schema.path), &matched)?;
    }
    if !unmapped.is_empty() {
        // Taplo still follows inline schema directives with --no-schema.
        check_schema(Path::new("tools/tasks/anything.json"), &unmapped)?;
    }
    Ok(())
}

#[derive(Deserialize)]
struct Config {
    schemas: Vec<Schema>,
}

#[derive(Deserialize)]
struct Schema {
    path: String,
    include: Vec<String>,
}

fn check_schema(path: &Path, files: &[String]) -> Result<()> {
    ensure!(path.is_file(), "missing schema {}", path.display());
    let url = Url::from_file_path(env::current_dir()?.join(path))
        .map_err(|_| anyhow::anyhow!("invalid schema path {}", path.display()))?;
    run_batches("check", Some(&url), files)
}

fn inputs() -> Result<Vec<String>> {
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
    let mut inputs = Vec::new();
    for relative in files.split_terminator('\0') {
        let path = Path::new(relative);
        match fs::metadata(path) {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error).with_context(|| format!("inspect {}", path.display())),
        }
        inputs.push(relative.to_owned());
    }
    Ok(inputs)
}

fn run_batches(operation: &str, schema: Option<&Url>, files: &[String]) -> Result<()> {
    let tool = if schema.is_some() { "taplo" } else { "tombi" };
    ensure!(
        operation == "format" || !files.is_empty(),
        "no TOML files to scan"
    );
    let root = env::current_dir()?;
    // Budget for paths and their quoting on Windows, and argv plus environment on Unix.
    let limit = if cfg!(windows) { 24_000 } else { 64_000 };
    let mut batch = Vec::new();
    let mut size = 0;
    let invoke = |paths: &[String]| {
        let mut command = crate::tools::provision::toml(tool)?;
        if let Some(url) = schema {
            command
                .env_remove("TAPLO_CONFIG")
                .env("RUST_LOG", "info")
                .args([
                    operation,
                    "--config",
                    ".taplo.toml",
                    "--colors",
                    "never",
                    "--schema",
                    url.as_str(),
                ]);
        } else {
            command.arg(operation).arg("--offline");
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
    for relative in files {
        let path = root.join(relative);
        // Tombi expands relative patterns but can silently skip escaped absolute patterns.
        let input = if tool == "tombi" {
            relative
        } else {
            path.to_str().context("TOML path must be UTF-8")?
        };
        let pattern = Pattern::escape(input);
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
