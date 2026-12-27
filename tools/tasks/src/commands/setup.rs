use crate::{
    command::CommandExt,
    tools::{ast, llvm, require, rust},
};
use anyhow::{Context, Result, bail};
use std::ffi::OsString;
use std::process::Command;

pub(crate) fn prepare(args: &[OsString]) -> Result<()> {
    for tool in args {
        match tool.to_str().context("tool name must be UTF-8")? {
            "build" => require("cargo")?,
            "build-nightly" => {
                rust::nightly_rustfmt()?;
            }
            "schema" => {
                for tool in ["tombi", "taplo"] {
                    crate::tools::provision::toml(tool)?
                        .arg("--version")
                        .run()?;
                }
            }
            "coverage" => llvm::ensure()?,
            "ast-grep" => ast::ast_grep()?.arg("--version").run()?,
            "cargo-edit" => Command::new("cargo")
                .args(["set-version", "--help"])
                .run()?,
            "audit" => require("cargo-audit")?,
            "outdated" => require("cargo-outdated")?,
            "clippy" => require("cargo-clippy")?,
            name @ ("bat" | "cargo" | "gh" | "git-cliff" | "jq" | "rsync" | "uv") => require(name)?,
            _ => bail!("unknown setup {tool:?}"),
        }
    }
    Ok(())
}
