use crate::{command::CommandExt, file::stage_file, lock};
use anyhow::{Context, Result};
use std::{collections::BTreeMap, ffi::OsString, fs, path::Path, process::Command};

#[cfg(test)]
mod tests;

pub(crate) fn update() -> Result<()> {
    let dir = Path::new(".tmp");
    let _lock = lock::acquire(dir, "themes.lock")?;
    let staging = tempfile::tempdir_in(dir)?;
    let checkout = staging.path();
    Command::new("git")
        .args([
            "clone",
            "-n",
            "--depth=1",
            "--filter=tree:0",
            "https://github.com/mbadolato/iTerm2-Color-Schemes.git",
        ])
        .arg(checkout)
        .run()?;
    Command::new("git")
        .current_dir(checkout)
        .args(["sparse-checkout", "set", "--no-cone", "/termframe"])
        .run()?;
    Command::new("git")
        .current_dir(checkout)
        .arg("checkout")
        .run()?;
    let themes = Path::new("assets/themes");
    let baseline = read_themes(themes)?;
    let staged_themes = checkout.join("staged-themes");
    fs::create_dir(&staged_themes)?;
    Command::new("rsync")
        .arg("-a")
        .arg(themes.join(""))
        .arg(&staged_themes)
        .run()?;
    Command::new("rsync")
        .args(["-a", "--delete"])
        .arg(checkout.join("termframe/"))
        .arg(&staged_themes)
        .arg("--exclude-from=assets/themes/.rsync-exclude")
        .run()?;
    Command::new("cargo")
        .args(["tidy-themes", "--"])
        .arg(&staged_themes)
        .arg(staged_themes.join(".aliases.json"))
        .run()?;

    let staged = read_themes(&staged_themes)?;
    anyhow::ensure!(
        read_themes(themes)? == baseline,
        "theme files changed during staging; retry the update"
    );

    // Keep the old references valid until all files named by the new aliases exist.
    let mut entries: Vec<_> = staged.iter().collect();
    entries.sort_by_key(|(name, _)| *name == ".aliases.json");
    for (name, bytes) in entries {
        let previous = baseline.get(name);
        if previous == Some(bytes) {
            continue;
        }
        let dest = themes.join(name);
        let file = stage_file(&dest, bytes)?;
        publish_theme(&dest, file, previous.map(Vec::as_slice))?;
    }
    for (name, bytes) in &baseline {
        if !staged.contains_key(name) {
            let dest = themes.join(name);
            check_theme(&dest, bytes)?;
            fs::remove_file(dest)?;
        }
    }
    Ok(())
}

fn read_themes(dir: &Path) -> Result<BTreeMap<OsString, Vec<u8>>> {
    fs::read_dir(dir)?
        .map(|entry| {
            let entry = entry?;
            anyhow::ensure!(
                entry.file_type()?.is_file(),
                "expected a theme file at {}",
                entry.path().display()
            );
            Ok((entry.file_name(), fs::read(entry.path())?))
        })
        .collect()
}

fn publish_theme(
    path: &Path,
    file: tempfile::NamedTempFile,
    previous: Option<&[u8]>,
) -> Result<()> {
    if let Some(previous) = previous {
        check_theme(path, previous)?;
        file.persist(path)?;
    } else {
        file.persist_noclobber(path)
            .with_context(|| format!("publish new theme at {}", path.display()))?;
    }
    Ok(())
}

fn check_theme(path: &Path, expected: &[u8]) -> Result<()> {
    let unchanged = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => expected == fs::read(path)?.as_slice(),
        Ok(_) => false,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => return Err(error.into()),
    };
    anyhow::ensure!(
        unchanged,
        "{} changed during publication; retry the update",
        path.display()
    );
    Ok(())
}

pub(crate) fn tidy(args: &[OsString]) -> Result<()> {
    Command::new("cargo")
        .args(["tidy-themes", "--"])
        .args(args)
        .run()
}
