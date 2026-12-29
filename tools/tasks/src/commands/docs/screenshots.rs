use crate::{command::CommandExt, file::stage_file};
use anyhow::{Result, ensure};
use std::{
    env,
    fs::{self, File},
    path::Path,
    process::Command,
};

fn renderer() -> Result<Command> {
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
    command.args([
        "--config",
        "-",
        "--embed-fonts",
        "true",
        "--subset-fonts",
        "true",
    ]);
    Ok(command)
}

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Write,
    Check,
}

impl Action {
    fn render(self, command: &mut Command, output: &str) -> Result<()> {
        let path = Path::new(output);
        ensure!(!path.is_symlink(), "refusing screenshot symlink {output}");
        let svg = command.read_stdout()?;
        ensure!(!svg.is_empty(), "empty screenshot for {output}");
        match self {
            Self::Check => ensure!(
                fs::read(path)? == svg.as_bytes(),
                "{output} is out of date. Run 'just screenshots' and commit the updated SVGs"
            ),
            Self::Write => {
                stage_file(path, svg.as_bytes())?.persist(path)?;
            }
        }
        Ok(())
    }
}

pub(crate) fn help(mode: &str, action: Action) -> Result<()> {
    let mut command = renderer()?;
    let exe = command.get_program().to_owned();
    command
        .args([
            "--title",
            "termframe --help",
            "--mode",
            mode,
            "-W",
            "107",
            "-H",
            "auto",
            "--",
        ])
        .arg(&exe)
        .args(["--config", "-", "--help"]);
    action.render(&mut command, &format!("doc/help-{mode}.svg"))
}

const FONTS: &str = "JetBrains Mono, Fira Code, Cascadia Code, Source Code Pro, Consolas, Menlo, Monaco, DejaVu Sans Mono, monospace";

fn python() -> Result<String> {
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
    Ok(python)
}

pub(crate) fn sample(mode: &str, action: Action) -> Result<()> {
    let mut command = renderer()?;
    command
        .args(["--font-family", FONTS, "--mode", mode])
        .args([
            "-W",
            "79",
            "-H",
            "24",
            "--title",
            "termframe sample",
            "--",
            &python()?,
            "scripts/sample",
            mode,
        ]);
    action.render(&mut command, &format!("doc/sample-{mode}.svg"))
}

fn kebabcase(value: &str) -> String {
    heck::ToKebabCase::to_kebab_case(value)
}

pub(crate) fn color_table(theme: &str, mode: &str) -> Result<()> {
    let title = format!("{theme} ({mode})");
    let theme = kebabcase(theme);
    let mode = kebabcase(mode);
    Command::new("cargo")
        .args([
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
            &mode,
        ])
        .args([
            "-W",
            "80",
            "-H",
            "40",
            "--theme",
            &theme,
            "--bold-is-bright",
            "true",
            "--bold-font-weight",
            "normal",
            "--title",
            &title,
            "--output",
            &format!("doc/color-table-{theme}-{mode}.svg"),
            "--",
            &python()?,
            "scripts/color-table.py",
        ])
        .run()
}

pub(crate) fn dusk(action: Action) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let cast = dir.path().join("dusk.cast");
    Command::new("uv")
        .args(["run", "--script", "doc/guide/wave.py"])
        .stdout(File::create(&cast)?)
        .run()?;
    for mode in ["dark", "light"] {
        let mut command = renderer()?;
        command.arg("--cast").arg(&cast).args([
            "--title",
            "pacific dusk",
            "--mode",
            mode,
            "--font-size",
            "16",
            "--fps",
            "10",
            "--max-idle",
            "0.1",
        ]);
        action.render(&mut command, &format!("doc/guide/dusk-{mode}.svg"))?;
    }
    Ok(())
}
