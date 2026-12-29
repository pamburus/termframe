# Build and test termframe

The Rust toolchain version is pinned in `rust-toolchain.toml`. Common tasks are available as [just](https://github.com/casey/just) recipes; run `just` to list public recipes.

| Task | Command |
| --- | --- |
| Build | `just build` |
| Run | `just run -- <args>` |
| Run tests | `just test` |
| Run doctests | `just test-docs` |
| Run Clippy | `just lint` |
| Run shared lint checks | `just lint-all` |
| Format code | `just fmt` |
| Show changed lines not covered by tests | `just uncovered` |
| Regenerate the README screenshots | `just screenshots` |
| Bump the version | `just bump`, `just bump minor` or `just bump major` |
| Run the portable CI checks locally | `just ci` |

The help screenshot recipe uses the current worktree build of termframe to
produce and render `--help` output. Both processes load the embedded configuration
through `--config -`.

## First run

Keep Git available after checkout. Recipes use it to select lint inputs,
check generated files, compare revisions and create test repositories.

The contributor tools are Cargo from rustup, just and uv. Run recipes on Linux,
macOS or Windows with the host build environment needed by Rust, including
the native linker. Rustup reads `rust-toolchain.toml` and supplies Clippy,
nightly rustfmt and LLVM tools as needed. Keep the checkout history and
`origin/main` available for `just uncovered`. This runs `just coverage` automatically.

Allow network access on first use. Cargo installs cargo-binstall
when needed to install Nextest, Taplo and cargo-edit. It builds pinned arch-lint
and mdBook under `target/task-tools`. uv supplies Python, script dependencies,
Tombi and Node with npm when missing. npm downloads the Markdown
linter. TOML and Python scans include tracked and new non-ignored files.

`just ci` runs the host checks, coverage and doctests. Continuous profiling
is available on Linux and macOS. Workflow replays cache a verified act
release for Linux, macOS and Windows on x86-64 and ARM64.

## Adding contributor tasks

Give routine contributor tasks public, documented just recipes. Keep rare
debugging commands out of the main recipe list. Either mark the recipe
`[private]` and document it only in the relevant contribution guideline,
or group related debugging recipes in a just submodule.

Add individual regression tests to the relevant suite or CI job. Document
the task the suite supports. A test case or historical fixture does not
need its own recipe or instructions in the contributor guide.

Dispatch every recipe through the Cargo runner in `tools/tasks` and
provision missing tools there. Wherever you recommend a task to
contributors, show its `just` recipe. Keep shell commands, system Python
and manual install steps out of those instructions. Document when
to run the recipe and what success looks like. Run `just test-scripts`
to check these paths and the guide's recipe names.

### Python filenames

Prefix Python test scripts with `test-`. Use lowercase kebab-case, as in
`release-notes.py` and `test-release-regressions.py`. Do not use underscores.
Give importable library modules and packages short lowercase names using
letters and, when useful, digits. Keep Python’s reserved filenames such
as `__init__.py` unchanged.

## CI and maintainer operations

Run every Python script through uv, including CI tests and maintainer
automation. Declare `requires-python` and `dependencies` in a
[PEP 723](https://peps.python.org/pep-0723/) inline script block.
Use `dependencies = []` for standard-library scripts. Prefer uv scripts
for workflow logic. Only CI workflows may use shell scripts, and only
when that makes the workflow simpler.

Some existing maintenance recipes still need additional tools. Keep
them out of contributor instructions until they provision those tools.
The local changes report requires authenticated GitHub CLI, git-cliff
and bat. Nix checks can skip validation when Nix is missing.

Linux CI additionally runs the Bash and jq coverage and security update
fixtures. Theme synchronization uses Git and rsync. Release automation
uses GitHub CLI.
Nix maintenance uses Nix, nixfmt or a Linux container.
