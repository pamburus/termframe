use crate::{command::CommandExt, file::stage_file};
use anyhow::{Context, Result};
use std::{env, fs, path::Path, process::Command};

fn home() -> Result<std::ffi::OsString> {
    env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .context("missing home directory")
}

pub(crate) fn install() -> Result<()> {
    let dir = Path::new(&home()?).join("share/man/man1");
    fs::create_dir_all(&dir)?;
    let page = Command::new("cargo")
        .args([
            "run",
            "--release",
            "--locked",
            "--",
            "--config",
            "-",
            "--man-page",
        ])
        .read_stdout()?;
    let path = dir.join("termframe.1");
    stage_file(&path, page.as_bytes())?.persist(&path)?;
    println!(
        "Ensure {} is added to MANPATH",
        dir.parent().context("missing man directory")?.display()
    );
    Ok(())
}
