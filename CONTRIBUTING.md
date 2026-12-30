# Contributing to termframe

Start with a Git checkout, Cargo from rustup, just and uv. Run `just`
to see the available tasks. See [development](doc/guidelines/development.md)
for first-run downloads and platform limits.

Start from the latest `main` and keep one GitHub issue per PR. Make your
change, run `just fmt` for Rust and TOML, then run `just ci` and
`just uncovered`. When the checks pass and no uncovered lines remain,
[submit one commit](#submit-a-change) and open a PR linking the issue.
File unrelated problems separately.

## Keep contributor tasks portable

Apply the same prerequisites to every `just` recipe and every task we
recommend to contributors, wherever the instructions appear. Give each
task a recipe that provisions missing tools. Write every Python script
as a uv script with [PEP 723](https://peps.python.org/pep-0723/) inline
metadata, including tests and CI scripts. Prefer uv scripts in CI too.
Use shell scripts only in CI workflows where they simplify the job.
See [adding contributor tasks](doc/guidelines/development.md#adding-contributor-tasks).

## Find the guide for your task

| I want to… | Start here |
| --- | --- |
| Build or run termframe | [Set up the tools and run recipes](doc/guidelines/development.md) |
| Write Rust or add tests | [Imports, platform modules and test conventions](doc/guidelines/rust.md) |
| Fix a bug | [Reproduce it on the previous release](doc/guidelines/fixes.md) |
| Change configuration | [Regenerate the schemas](doc/guidelines/assets.md#configuration-schemas) |
| Change CLI help or rendered output | [Refresh the screenshots](doc/guidelines/assets.md#readme-screenshots) |
| Edit or publish the guide | [Preview the book and theme gallery](doc/guidelines/assets.md#user-guide) |
| Run or troubleshoot lint checks | [Choose a check](doc/guidelines/lint.md) |
| Change which CI jobs run | [Update the classifier and replay job selection](doc/guidelines/ci.md) |
| Update dependencies | [Check bump minimums](doc/guidelines/versioning.md#dependency-updates) and [review licenses](doc/guidelines/versioning.md#dependency-review) |
| Write a commit or PR title | [Choose a type and phrase the subject](doc/guidelines/commits.md) |
| Explain a breaking change or group related work | [Write release details and migration advice](doc/guidelines/release-notes.md) |

## Submit a change

1. **Check the version.** If the change affects what users install, [bump the pre-release version](doc/guidelines/versioning.md) once. Skip the bump for tooling, tests and documentation outside the product.
2. **Verify the change.** Run the relevant checks. Use `just ci` for the portable suite. Every changed line must be covered by tests. Run `just uncovered` before opening the PR. It must report nothing.
3. **Prepare one commit.** Use the same [Conventional Commit subject](doc/guidelines/commits.md) for the commit, PR and squash. Keep it under 70 characters. Include `Refs: #N` in the commit footer.
4. **Open the PR.** Explain the change, include `Closes #N` and provide a verification checklist with [evidence](#evidence). For fixes, include a [regression assessment](doc/guidelines/fixes.md) and identify any unreleased causes in the commit.
5. **Update the same commit.** Amend and force-push with a lease. After rebasing, recheck the bump against `main`. Before merging, [check the squash body and trailers](doc/guidelines/commits.md#check-the-squash-message).

## Evidence

Use `just run-debug -- <args>` to reproduce behavior with debug logging.
Include the relevant output before and after the change in the issue or PR.

If some evidence cannot be collected, for example for a platform you have no access to, say so explicitly.
