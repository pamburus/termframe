pub(crate) mod ast;
pub(crate) mod llvm;
pub(crate) mod provision;
pub(crate) mod rust;

use anyhow::Result;
use std::{env, path::Path};

pub(crate) fn available(tool: &str) -> bool {
    available_filename(&format!("{tool}{}", env::consts::EXE_SUFFIX))
}

fn available_filename(name: &str) -> bool {
    env::var_os("PATH")
        .is_some_and(|paths| env::split_paths(&paths).any(|dir| is_executable(&dir.join(name))))
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use rustix::fs::{Access, AtFlags, CWD, accessat};
    path.is_file() && accessat(CWD, path, Access::EXEC_OK, AtFlags::EACCESS).is_ok()
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

pub(crate) fn require(tool: &str) -> Result<()> {
    anyhow::ensure!(available(tool), "install {tool} and add it to PATH");
    Ok(())
}
