# Build and test termframe

The Rust toolchain version is pinned in `rust-toolchain.toml`. Common tasks are available as [just](https://github.com/casey/just) recipes; run `just` to list them all.

| Task | Command |
| --- | --- |
| Build | `just build` |
| Run | `just run -- <args>` |
| Run tests | `just test` (requires Nextest) |
| Run doctests | `just test-docs` |
| Run Clippy | `just lint` |
| Run shared lint checks | `just lint-all` |
| Format code | `just fmt` |
| Show changed lines not covered by tests | `just uncovered` |
| Regenerate the help screenshots | `just help` |
| Bump the version | `just bump`, `just bump minor` or `just bump major` |
| Run the portable CI checks locally | `just ci` |

The help screenshot recipe uses the current worktree build of termframe to
produce and render `--help` output. Both processes load the embedded configuration
through `--config -`.

## Recipe prerequisites

The recipes dispatch through Cargo to the Rust task runner in `tools/tasks`.
The runner's `main.rs` handles argument decoding and dispatch. Recipe behavior
lives under `commands`, and tool provisioning lives under `tools`.
Install Just and the repository's pinned Rust toolchain on Linux, macOS or
Windows. Recipes pass arguments as separate values, so quote arguments containing
spaces in your shell as usual.

Script and screenshot tasks use uv for Python. The architecture recipe installs
its pinned `arch-lint` under `target/task-tools` when needed. Schema checks need
Tombi and Taplo. TOML recipes check tracked and new non-ignored files. Theme
updates require Git and rsync. Release tasks use GitHub CLI, and `just changes` needs git-cliff, bat and
an authenticated GitHub CLI. Coverage runs the workspace tests with Nextest and uses LLVM tools from the
active Rust toolchain. `just ci` runs the coverage suite and doctests separately.
Linux CI also runs `build/ci/test-coverage.sh` and
`build/ci/test-security-update.sh`. To run those fixtures locally, install Bash
and jq and invoke the scripts directly.
Continuous coverage profiling is enabled on Linux and macOS.

The Nix update and formatting recipes use local `nix` or `nixfmt` when
available. Otherwise they need Docker with Linux containers and access to mount
the checkout. The Docker fallback supports x86-64 and ARM64 hosts.
`just fmt-check-nix` skips its check when Nix is unavailable.
