use crate::{command::CommandExt, tools::ast::ast_grep};
use anyhow::{Context, Result};
use std::{env, process::Command};

pub(crate) fn check_architecture() -> Result<()> {
    let version = env::var("ARCH_LINT_VERSION").context("missing arch-lint version from just")?;
    let mut command = Command::new("uv");
    let matches_version = Command::new("arch-lint")
        .arg("--version")
        .output()
        .is_ok_and(|result| {
            result.status.success()
                && String::from_utf8_lossy(&result.stdout).trim_end()
                    == format!("arch-lint {version}")
        });
    if matches_version {
        command.env("ARCH_LINT", "arch-lint");
    } else {
        let root = env::current_dir()?
            .join("target/task-tools")
            .join(format!("arch-lint-{version}"));
        let exe = root
            .join("bin")
            .join(format!("arch-lint{}", env::consts::EXE_SUFFIX));
        if !exe.is_file() {
            Command::new("cargo")
                .args([
                    "install",
                    "arch-lint-cli",
                    "--version",
                    &version,
                    "--locked",
                    "--root",
                ])
                .arg(root)
                .run()?;
        }
        command.env("ARCH_LINT", exe);
    }
    command
        .args([
            "run",
            "--no-project",
            "python",
            "build/architecture/check.py",
        ])
        .run()
}

pub(crate) fn check_platform_implementations() -> Result<()> {
    ast_grep()?
        .args([
            "test",
            "--config",
            "build/platform-lint/sgconfig.yml",
            "--skip-snapshot-tests",
        ])
        .run()?;
    ast_grep()?
        .args([
            "scan",
            "--config",
            "build/platform-lint/sgconfig.yml",
            "src/appdirs.rs",
            "src/cast/recorder.rs",
            "src/term/session.rs",
        ])
        .run()
}
