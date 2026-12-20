use anyhow::Result;
use std::{fs, path::Path};

pub(crate) fn acquire(dir: &Path, name: &str) -> Result<fs::File> {
    fs::create_dir_all(dir)?;
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(name))?;
    lock.lock()?;
    Ok(lock)
}
