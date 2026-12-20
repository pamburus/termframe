use crate::{command::CommandExt, tools::available};
use anyhow::{Result, bail};
use std::{env, process::Command};

fn nix(tool: &str, args: &[&str]) -> Result<()> {
    if available(tool) {
        return Command::new(tool).args(args).run();
    }
    docker_image()?;
    let platform = match env::consts::ARCH {
        "aarch64" => "linux/arm64",
        "x86_64" => "linux/amd64",
        arch => bail!("no Nix Docker platform configured for {arch}"),
    };
    let mount = format!("{}:/etc/nixos", env::current_dir()?.display());
    Command::new("docker")
        .args([
            "run",
            "--rm",
            "-t",
            "--platform",
            platform,
            "--security-opt",
            "seccomp=unconfined",
            "-v",
            &mount,
            "-w",
            "/etc/nixos",
            "termframe-nixos-helper",
            tool,
        ])
        .args(args)
        .run()
}

pub(crate) fn docker_image() -> Result<()> {
    Command::new("docker")
        .args(["build", "-t", "termframe-nixos-helper", "build/docker/nix"])
        .run()
}

pub(crate) fn format() -> Result<()> {
    nix("nixfmt", &["."])
}

pub(crate) fn check_format() -> Result<()> {
    if available("nix") {
        Command::new("nix").args(["fmt", "--check"]).run()?;
    }
    Ok(())
}

pub(crate) fn update() -> Result<()> {
    nix("nix", &["flake", "update"])
}
