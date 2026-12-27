# Run lint checks

`just lint-all` runs Clippy on your host and `just lint-portable` runs the platform-neutral checks. Each recipe below can run independently. `just lint -- -W clippy::pedantic` still forwards arguments to Cargo. To experiment with advisory Rust lints, run Cargo directly with your chosen warning flags outside the blocking recipes.

| Recipe | Tool and version source | Scope | Typical runtime | CI status and owner |
| --- | --- | --- | --- | --- |
| `just lint` | Clippy from `rust-toolchain.toml` | Locked workspace, all targets and features, host-specific cfg | Rebuild on a cold cache, incremental thereafter | Blocking on Linux, macOS and Windows. Rust maintainers |
| `just fmt-check-rust` | Latest installed nightly rustfmt, latest nightly in CI | Workspace Rust sources | Subsecond | Blocking on Linux. Rust maintainers |
| `just check-tombi` | Tombi from the pinned setup action in CI | Repository TOML files configured by `tombi.toml`, including asset schemas | Subsecond offline | Errors block on Linux, lint warnings are advisory. Config maintainers |
| `just check-taplo` | Taplo from the pinned setup action in CI | TOML syntax and local schemas mapped in `tombi.toml` | A few seconds | Blocking on Linux. Config maintainers |
| `just lint-python` | Ruff pinned in `justfile` via uv | Python scripts and tests under `scripts/` and `build/` | Subsecond with cached Ruff | Blocking on Linux. Tooling maintainers |
| `just lint-markdown` | npm version pinned in `justfile` | Root Markdown and `doc/guidelines/*.md` with `.markdownlint.json` | Seconds after npm setup | Blocking on Linux. Docs maintainers |
| `just check-schema` | Workspace generator and `Cargo.lock` | Published schemas | Rust build on a cold cache | Blocking on Linux. Config maintainers |
| `just check-assets` | Workspace build and `Cargo.lock` | Tracked generated assets | Rust build on a cold cache | Blocking on Linux. Asset maintainers |
| `nix flake check --print-build-logs --all-systems --no-update-lock-file` | Nix installer action and `flake.lock` | Flake outputs, in the separate `test-nix` job | Store and substituter dependent | Blocking in CI. Nix maintainers |

Install Rust via rustup, just, and Node.js 22 or newer with npm. Install Tombi and Taplo on your PATH. You can install Tombi with Homebrew or `uv tool install tombi`. If you use uv, run `uv tool update-shell` and open a new shell so the recipe can find the installed executable. For exact TOML parity, compare `tombi --version` and `taplo --version` with the installers in `.github/workflows/ci.yml`; replace an already installed binary if necessary. Update stale nightly rustfmt with `rustup update nightly`. Run scans from the checkout and keep the lint configuration and input files present. A scanner exit failure or a scan with zero inputs fails the recipe. Both validators run offline. Add asset mappings to `tombi.toml`. Taplo uses an empty schema for unmapped files so remote editor directives cannot trigger downloads.

The test matrix still builds and tests each host. Rust artifacts use the existing Rust cache keyed by toolchain and Cargo inputs. The Tombi action manages its schema cache. CI caches npm downloads by platform and lint recipe/configuration. Nix uses its separate store cache. `just ci` runs the local checks on the current host. Run the Nix command separately for flake parity.

Keep experimental rules advisory until clean and failing fixtures demonstrate the expected exit status and actionable diagnostics. Review the baseline before changing a rule to blocking and record accepted debt by rule and path in a removal issue. Record cold and warm timings with the same toolchain and fixture. For tool upgrades, run the same fixtures on both versions and restore the previous pin to verify rollback.

## Python script checks

Run `just lint-python` with uv on PATH. It checks tracked and new
non-ignored Python files with Pyflakes (`F`) and reports unreadable inputs
(`E902`). Ruff ignores ambient configuration and writes no fixes or lint
cache. The check leaves inline interpreter requirements unchanged.

Ruff 0.17.8 found no blocking diagnostics across 24 files, including tests
that load modules dynamically. On Apple silicon with the task runner built,
the recipe took 1.39 seconds with an empty uv cache and 0.20 seconds warm.
Sampling `B,S6,BLE,TRY` on the same files before adding the lint fixture
gave 2 bugbear, 97 subprocess and 34 exception diagnostics. For example,
S607 flags deliberate PATH lookup of Git in the PR classifier. Keep these
rules advisory pending individual review. Run `just test-scripts` to check
the clean case, undefined names, missing files and empty input.

## Workflow and shell checks

Run `uv run --script build/ci/lint-actions.py` from the checkout root.
The Linux test job runs the same static checks when build checks are
enabled. No GitHub token or release commands are needed. Empty input sets,
tool errors and failed probes fail the step. Findings remain advisory
while CI maintainers review the baseline.

The script pins actionlint 1.7.12 and ShellCheck 0.12.0 via their Python
packages. It checks a Bash process substitution with a quoted argument,
then requires SC2086 when the quotes are removed and an expression error
for an unknown context. These probes exercise the custom Bash shell used
by update jobs. Workflow diagnostics point to the run step and give the
line and column within its script. Quote expansions such as `"$GITHUB_ENV"`
and use a context available at the expression's location.

At `1d1bff08` the 11 workflows produced 11 findings after allowing the
Ubuntu 26.04 label. SC2086 affects build and theme update redirects.
Review SC2016 (literal strings), SC1083 (Git revision braces), SC2193
(expression placeholders) and the unrecognized concurrency `queue` key
before enforcing them. ShellCheck uses each tracked `.sh` or `.bash`
file's shebang. All ten use Bash. Its only finding was SC2086 at
`scripts/cargo-update-to-table.sh:6` where `dirname "$0"` would preserve
spaces. Keep behavior fixes separate.

Actionlint checks workflow YAML and Bash run steps, including the
`-euo` and `-euxo pipefail {0}` templates. It does not lint the Bash
bodies of the three composite actions or the just recipes dispatched
through the Rust task runner. ShellCheck cannot check the PowerShell
step in `ci.yml`. No PowerShell analyzer runs here.

For a separate security audit run
`uv run --no-project --with zizmor==1.33.1 zizmor --offline .github`.
It scanned all three composites and the workflows at the same revision,
reporting 57 unsuppressed findings. Template injection overlaps CodeQL's
Actions scope and touches the same release comparison at line 73 as
SC2193. Review interpolations and pass values through environment variables.
The repository had no open CodeQL alerts at audit time. Zizmor additionally
flagged nine GitHub App token grants, including `update-themes.yml:39`.
Check the required permissions and narrow each grant before changing it.
The composite reference at `prepare-release/action.yml:53` drew a syntax
suggestion. Keep zizmor manual pending triage of the security findings.

## Check Rust imports

Run these advisory checks separately so each diagnostic has one source.

```sh
cargo clippy --locked --workspace --all-targets --all-features -- --force-warn unused_qualifications
cargo clippy --locked --workspace --all-targets --all-features -- --force-warn clippy::absolute_paths
```

The workspace trial on macOS with Clippy 1.100 at `9754c6e` found 117 rustc
locations and 309 Clippy locations, with 19 shared locations. Rustc also flags
qualified derives in `src/cli.rs`. Clippy flagged the timeout constructor in
`src/main.rs` at 167:26 before it was changed to use the direct import.
Keep both checks advisory and inspect suggestions before editing. When the
checks overlap, start with the rustc diagnostic.

Clippy defaults to a two-segment limit. Raising it to three silences both
`std::time::Duration` and the necessary full path in the collision fixture.
Allowing all of `std` also hides the direct-import opportunities. See the
[Clippy configuration reference](https://doc.rust-lang.org/clippy/lint_configuration.html#absolute-paths-max-segments).

Which type deserves the short name remains a review decision. Handle broader cleanup separately.

To reproduce the fixture, run from the repository root. Repeat with
`--cfg test` to select the alternate import and with `--cfg probe` to add
deliberately overqualified cases. Each run of the block uses a fresh scratch
directory.

```sh
(
  out_dir=$(mktemp -d) || exit 1
  trap 'rm -rf -- "$out_dir"' EXIT
  rustc --edition=2024 --crate-type=lib --emit=metadata -W unused_qualifications \
    --out-dir "$out_dir" build/import-lint/paths.rs || exit 1
  clippy-driver --edition=2024 --crate-type=lib --emit=metadata -W clippy::absolute_paths \
    --out-dir "$out_dir" build/import-lint/paths.rs
)
```

Rustc is silent without `--cfg probe` and reports the two redundant paths in
`direct` with it. Clippy always reports the full path in `collision` and
reports five additional paths in `direct` and `missing_import` with the
probe enabled. Both miss the shorter-import opportunity in `parent_only`.
The results are the same with the alternate cfg import.
