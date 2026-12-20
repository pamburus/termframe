use anyhow::{Context, Result};
#[cfg(unix)]
use std::fs;
use std::{io::Write, path::Path};

pub(crate) fn stage_file(path: &Path, bytes: &[u8]) -> Result<tempfile::NamedTempFile> {
    let builder = tempfile::Builder::new();
    #[cfg(unix)]
    let (mut builder, permissions) = {
        let permissions = match fs::metadata(path) {
            Ok(metadata) => Some(metadata.permissions()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(error.into()),
        };
        (builder, permissions)
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut file = builder.tempfile_in(path.parent().context("missing destination directory")?)?;
    file.write_all(bytes)?;
    #[cfg(unix)]
    if let Some(permissions) = permissions {
        file.as_file().set_permissions(permissions)?;
    }
    Ok(file)
}
