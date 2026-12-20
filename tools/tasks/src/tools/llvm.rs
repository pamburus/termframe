use crate::command::CommandExt;
use anyhow::{Context, Result};
use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

pub(crate) fn bin() -> Result<PathBuf> {
    let sysroot = Command::new("rustc")
        .args(["--print", "sysroot"])
        .read_stdout()?;
    let info = Command::new("rustc").arg("-vV").read_stdout()?;
    let host = info
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .context("missing Rust host triple")?;
    Ok(Path::new(sysroot.trim_end())
        .join("lib/rustlib")
        .join(host)
        .join("bin"))
}

pub(crate) fn ensure() -> Result<()> {
    if !bin()?
        .join(format!("llvm-profdata{}", env::consts::EXE_SUFFIX))
        .is_file()
    {
        Command::new("rustup")
            .args(["component", "add", "llvm-tools-preview"])
            .run()?;
    }
    Ok(())
}
