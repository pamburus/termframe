use crate::command::CommandExt;
use anyhow::Result;
use std::{env, path::Path, process::Command};

pub(crate) fn help(mode: &str) -> Result<()> {
    let target = env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into());
    let exe = Path::new(&target)
        .join("debug")
        .join(format!("termframe{}", env::consts::EXE_SUFFIX));
    let exe = exe.canonicalize()?;
    // Keep the Windows environment needed to locate system programs and the user profile.
    let mut command = Command::new(&exe);
    command.env_clear();
    for key in ["HOME", "PATH", "USERPROFILE", "SystemRoot", "TEMP", "TMP"] {
        if let Some(value) = env::var_os(key) {
            command.env(key, value);
        }
    }
    command
        .args([
            "--config",
            "-",
            "--title",
            "termframe --help",
            "--mode",
            mode,
            "-o",
            &format!("doc/help-{mode}.svg"),
            "-W",
            "107",
            "-H",
            "auto",
            "--",
        ])
        .arg(&exe)
        .args(["--config", "-", "--help"])
        .run()
}

const FONTS: &str = "JetBrains Mono, Fira Code, Cascadia Code, Source Code Pro, Consolas, Menlo, Monaco, DejaVu Sans Mono, monospace";

fn screenshot(mode: &str, theme: Option<&str>, title: &str) -> Result<()> {
    // Resolve or provision the interpreter before termframe starts capturing output.
    let python = Command::new("uv")
        .args([
            "run",
            "--no-project",
            "--python",
            ">=3.12",
            "python",
            "-c",
            "import sys; sys.stdout.buffer.write(sys.executable.encode('utf-8'))",
        ])
        .read_stdout()?;
    anyhow::ensure!(!python.is_empty(), "uv returned no Python executable");
    let mut command = Command::new("cargo");
    command.args([
        "run",
        "--locked",
        "--",
        "--config",
        "-",
        "--embed-fonts",
        "true",
        "--font-family",
        FONTS,
        "--mode",
        mode,
    ]);
    if let Some(theme) = theme {
        command.args([
            "-W",
            "80",
            "-H",
            "40",
            "--theme",
            theme,
            "--bold-is-bright",
            "true",
            "--bold-font-weight",
            "normal",
            "--title",
            title,
            "--output",
            &format!("doc/color-table-{theme}-{mode}.svg"),
            "--",
            &python,
            "scripts/color-table.py",
        ]);
    } else {
        command.args([
            "-W",
            "79",
            "-H",
            "24",
            "--title",
            "termframe sample",
            "--output",
            &format!("doc/sample-{mode}.svg"),
            "--",
            &python,
            "scripts/sample",
            mode,
        ]);
    }
    command.run()
}

fn kebabcase(value: &str) -> String {
    heck::ToKebabCase::to_kebab_case(value)
}

pub(crate) fn sample(mode: &str) -> Result<()> {
    screenshot(mode, None, "")
}

pub(crate) fn color_table(theme: &str, mode: &str) -> Result<()> {
    screenshot(
        &kebabcase(mode),
        Some(&kebabcase(theme)),
        &format!("{theme} ({mode})"),
    )
}
