use anyhow::{Context, Result};
use std::process::{Command, Stdio};

pub(crate) trait CommandExt {
    fn run(&mut self) -> Result<()>;
    fn read_stdout(&mut self) -> Result<String>;
}

impl CommandExt for Command {
    fn run(&mut self) -> Result<()> {
        let status = self.status().with_context(|| format!("start {self:?}"))?;
        anyhow::ensure!(status.success(), "{self:?} exited with {status}");
        Ok(())
    }

    fn read_stdout(&mut self) -> Result<String> {
        let result = self
            .stderr(Stdio::inherit())
            .output()
            .with_context(|| format!("start {}", self.get_program().to_string_lossy()))?;
        anyhow::ensure!(
            result.status.success(),
            "{} exited with {}",
            self.get_program().to_string_lossy(),
            result.status
        );
        Ok(String::from_utf8(result.stdout)?)
    }
}
