use crate::command::CommandExt;
use anyhow::Result;
use std::ffi::OsString;
use std::process::Command;

pub(crate) fn clippy(args: &[OsString]) -> Result<()> {
    Command::new("cargo")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env("RUSTFLAGS", "-Dwarnings")
        .env("CARGO_BUILD_WARNINGS", "deny")
        .args(["clippy", "--workspace", "--all-targets", "--all-features"])
        .args(args)
        .run()
}
