use anyhow::{Context, Result};
use std::{env, process::Command};

pub(crate) fn ast_grep() -> Result<Command> {
    let version = env::var("AST_GREP_VERSION").context("missing ast-grep version from just")?;
    let mut command = Command::new("uv");
    command.args([
        "tool",
        "run",
        "--isolated",
        "--from",
        &format!("ast-grep-cli=={version}"),
        "ast-grep",
    ]);
    Ok(command)
}
