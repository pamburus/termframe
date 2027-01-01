//! Runs the contributor recipes from Just without a shell.

mod command;
mod commands;
mod file;
mod lock;
mod python;
mod tools;

use anyhow::{Context, Result, bail};
use command::CommandExt;
use commands::docs::screenshots::Action;
use commands::{build, check, docs, fmt, lint, nix, release, setup, test, themes};
use std::{env, ffi::OsString, process::Command};

fn dispatch(task: &str, args: &[OsString]) -> Result<()> {
    let arg = |index: usize| {
        args.get(index)
            .context("missing recipe argument")?
            .to_str()
            .context("recipe argument must be UTF-8")
    };
    match task {
        "guide" | "test-guide" | "guide-build" | "preview" => {
            python::script("build/theme-gallery/preview.py", &[task.into()])
        }
        "replay-ci" => python::script("build/replay.py", &["ci".into()]),
        "replay-pages" => python::script("build/replay.py", &["pages".into()]),
        "generate-schemas" => Command::new("cargo")
            .args(["run", "--locked", "-p", "generate-schemas"])
            .run(),
        "generate-fonts" => python::script("assets/test/input/fonts/generate.py", &[]),
        "generate-integration-fonts" => python::script("assets/test/input/fonts/subset.py", &[]),
        "template-eol" => Command::new("git")
            .args(["ls-files", "--eol", "templates"])
            .run(),
        "audit-actions" => Command::new("uv")
            .args([
                "tool",
                "run",
                "--isolated",
                "zizmor==1.33.1",
                "--offline",
                ".github",
            ])
            .run(),
        "lint-imports" => lint::imports(),
        "test-imports" => python::script("build/import-lint/check.py", &[]),
        "lint-actions" => python::script("build/ci/lint-actions.py", &[]),
        "test-layout" => {
            python::script("build/test-layout/test-check.py", &[])?;
            python::script("build/test-layout/check.py", &[])
        }
        "evaluate-release" => python::script("build/ci/evaluate-release.py", &[]),
        "test-release-metadata" => python::script("build/ci/test-release-metadata.py", &[]),
        "test-classifier" => python::script("build/ci/test-classify-pr.py", &[]),
        "list" => Command::new("just").args(["--list"]).run(),
        "run-debug" => Command::new("cargo")
            .env("TERMFRAME_DEBUG_LOG", "debug")
            .arg("run")
            .args(args)
            .run(),
        "build" | "run" | "update" => build::cargo_task(task, args),
        "build-release" => build::release(args),
        "install" => build::install(),
        "release" => release::publish(),
        "bump" => release::version::bump(args),
        "version" => release::version::show_version(),
        "previous-tag" => release::version::show_previous_tag(),
        "validate-regressions" => python::script(
            "build/ci/release-notes.py",
            &["--validate".into(), arg(0)?.into()],
        ),
        "changes" => release::notes::changes(arg(0)?),
        "test" => test::nextest(args),
        "test-docs" => test::doctests(),
        "test-scripts" => test::scripts(),
        "check-architecture" => check::architecture::check_architecture(),
        "check-platform-implementations" => check::architecture::check_platform_implementations(),
        "clippy" => lint::clippy(args),
        "lint-python" => lint::python(),
        "lint-markdown" => lint::markdown(),
        "check-generated-schemas" => check::schema::check_generated(),
        "check-tombi" => fmt::toml::check_tombi(),
        "check-taplo" => fmt::toml::check_taplo(),
        "fmt" | "fmt-check" => fmt::report(task == "fmt-check"),
        "fmt-rust" | "fmt-check-rust" => fmt::rust::format(task == "fmt-check-rust"),
        "fmt-nix" => nix::format(),
        "fmt-toml" => fmt::toml::format(),
        "fmt-check-nix" => nix::check_format(),
        "update-themes" => themes::update(),
        "tidy-themes" => themes::tidy(args),
        "install-man-pages" => docs::man::install(),
        "help-for" => docs::screenshots::help(arg(0)?, Action::Write),
        "dusk" => docs::screenshots::dusk(Action::Write),
        "check-screenshots" => check::assets::check_screenshots(),
        "check-help" => check::assets::check_help(),
        "check-assets" => check::assets::check(),
        "sample-for" => docs::screenshots::sample(arg(0)?, Action::Write),
        "color-table" => docs::screenshots::color_table(arg(0)?, arg(1)?),
        "coverage" => test::coverage::collect(),
        "uncovered" => test::coverage::uncovered(arg(0)?),
        "update-nix" => nix::update(),
        "build-nix-docker-image" => nix::docker_image(),
        "setup" => setup::prepare(args),
        _ => bail!("unknown task {task}"),
    }
}

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let task = args.next().context("missing task")?;
    // Just appends the recipe name before its positional arguments.
    dispatch(
        task.to_str().context("task name must be UTF-8")?,
        &args.skip(1).collect::<Vec<_>>(),
    )
}
