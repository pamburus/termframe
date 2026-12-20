use super::{publish_theme, stage_file};
use std::fs;

#[test]
fn theme_publication_preserves_a_file_created_after_staging() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let destination = dir.path().join("theme.toml");
    let staged = stage_file(&destination, b"upstream")?;
    let staged_path = staged.path().to_owned();
    fs::write(&destination, b"local edit")?;

    assert!(publish_theme(&destination, staged, None).is_err());
    assert_eq!(fs::read(&destination)?, b"local edit");
    assert!(!staged_path.try_exists()?);
    Ok(())
}

#[test]
fn theme_publication_preserves_an_edit_after_staging() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let destination = dir.path().join("theme.toml");
    fs::write(&destination, b"original")?;
    let staged = stage_file(&destination, b"upstream")?;
    let staged_path = staged.path().to_owned();
    fs::write(&destination, b"local edit")?;

    assert!(publish_theme(&destination, staged, Some(b"original")).is_err());
    assert_eq!(fs::read(&destination)?, b"local edit");
    assert!(!staged_path.try_exists()?);
    Ok(())
}
