# Contributing to termframe

## Development setup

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

## Lint checks

`just lint-all` runs Clippy on your host and `just lint-portable` runs the platform-neutral checks. Each recipe below can run independently. `just lint -- -W clippy::pedantic` still forwards arguments to Cargo. To experiment with advisory Rust lints, run Cargo directly with your chosen warning flags outside the blocking recipes.

| Recipe | Tool and version source | Scope | Typical runtime | CI status and owner |
| --- | --- | --- | --- | --- |
| `just lint` | Clippy from `rust-toolchain.toml` | Locked workspace, all targets and features, host-specific cfg | Rebuild on a cold cache, incremental thereafter | Blocking on Linux, macOS and Windows. Rust maintainers |
| `just fmt-check-rust` | Latest installed nightly rustfmt, latest nightly in CI | Workspace Rust sources | Subsecond | Blocking on Linux. Rust maintainers |
| `just check-tombi` | Tombi from the pinned setup action in CI | Repository TOML files configured by `tombi.toml`, including asset schemas | Subsecond with cached schemas | Errors block on Linux, lint warnings are advisory. Config maintainers |
| `just check-taplo` | Taplo from the pinned setup action in CI | TOML syntax and schemas configured in `.taplo.toml` | A few seconds | Blocking on Linux. Config maintainers |
| `just lint-python` | Ruff pinned in `justfile` via uv | Python scripts and tests under `scripts/` and `build/` | Subsecond with cached Ruff | Blocking on Linux. Tooling maintainers |
| `just lint-markdown` | npm version pinned in `justfile` | Root Markdown, matching the previous CI scan, with `.markdownlint.json` | Seconds after npm setup | Blocking on Linux. Docs maintainers |
| `just check-schema` | Workspace generator and `Cargo.lock` | Published schemas | Rust build on a cold cache | Blocking on Linux. Config maintainers |
| `just check-assets` | Workspace build and `Cargo.lock` | Tracked generated assets | Rust build on a cold cache | Blocking on Linux. Asset maintainers |
| `nix flake check --print-build-logs --all-systems --no-update-lock-file` | Nix installer action and `flake.lock` | Flake outputs, in the separate `test-nix` job | Store and substituter dependent | Blocking in CI. Nix maintainers |

Install Rust via rustup, just, and Node.js 22 or newer with npm. Install Tombi and Taplo on your PATH. You can install Tombi with Homebrew or `uv tool install tombi`. If you use uv, run `uv tool update-shell` and open a new shell so the recipe can find the installed executable. For exact TOML parity, compare `tombi --version` and `taplo --version` with the installers in `.github/workflows/ci.yml`; replace an already installed binary if necessary. Update stale nightly rustfmt with `rustup update nightly`. Run scans from the checkout and keep the lint configuration and input files present. A scanner exit failure or a scan with zero inputs fails the recipe. Tombi schema-fetch warnings can be checked separately with `tombi lint --error-on-warnings` when diagnosing network or schema problems.

The test matrix still builds and tests each host. Rust artifacts use the existing Rust cache keyed by toolchain and Cargo inputs. The Tombi action manages its schema cache. CI caches npm downloads by platform and lint recipe/configuration. Nix uses its separate store cache. `just ci` runs the local checks on the current host. Run the Nix command separately for flake parity.

Keep experimental rules advisory until clean and failing fixtures demonstrate the expected exit status and actionable diagnostics. Review the baseline before changing a rule to blocking and record accepted debt by rule and path in a removal issue. Record cold and warm timings with the same toolchain and fixture. For tool upgrades, run the same fixtures on both versions and restore the previous pin to verify rollback. Keep TOML formatting rollout under #946 and expanded asset checks under #927.

### Python script checks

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

### Pull request CI inputs

[The PR classifier](build/ci/classify-pr.py) reports the kinds of changed
paths as a sorted JSON array. A rename contributes both paths. Exact file
mappings take precedence over directories, so generated screenshots under
`doc/` are assets and nested manifests are Cargo inputs. Unrecognized paths
are reported as `other`. An empty diff emits an empty array. Missing Git
history or an ambiguous merge base leaves the output unset.

[The CI workflow](.github/workflows/ci.yml) selects checks from that array.
It compares against complete sets of known kinds so a new kind or a mix
with an unknown path uses full validation. Pushes, scheduled scans, and
theme update branches run full checks.

| Jobs | Changes eligible for reduced checks | Other inputs |
| --- | --- | --- |
| Platform tests, cross builds, and extra target builds | Documentation. Linux still runs Markdown lint. | Rust sources, templates, embedded assets, generated schemas and screenshots, tests, Cargo manifests and lockfiles, toolchain and cross configuration, task runner, scripts, lint configuration, workflows, and local actions. |
| Nix | Documentation and release or security maintenance tools. | Flake inputs and lockfile, Nix package expressions, Rust package and build inputs, embedded assets, and CI setup. |
| Release rehearsal | Documentation. | Cargo version inputs, release tooling and fixtures, workflows, and local actions. |

When a PR changes only literal action SHAs in workflow or composite-action
YAML, the classifier reports `action-pins` and the CI job IDs that reach the
changed pins. It follows local actions and reusable workflows in the PR
merge tree. CI runs each affected job in full and keeps Markdown lint and
coverage. Classifier pin updates, mixed edits, unresolved local calls, and
unrecognized pin formats use full validation. Full validation also runs if
the classifier cannot run, including when uv cannot download a dependency.
The required Linux check reports a failed or cancelled classifier job when
the workflow continues. Tool versions in `with`, `env`, or shell commands
are regular workflow changes.

The platform matrices retain their existing check names. CodeQL continues
to produce all categories required by merge protection. Coverage uploads to
Codecov for its required statuses.

When adding a path mapping, add a fixture to
`python3 build/ci/test-classify-pr.py` that verifies the reported kinds. The
fixtures use uv to provision the classifier from its inline dependencies.
When changing check selection, review the job's commands, shared scripts,
and actions in the workflow. Run `python3 build/ci/test-check-selection.py`
with `act` and `yq` installed to replay the job conditions locally. The
replay replaces the step implementations with markers and verifies docs,
action pins, mixed changes, failure fallback, and selected-check failure.

### Workflow and shell checks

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

### Rust type imports

Prefer the shortest name that clearly identifies a type in the current scope.
Import types directly for type references and associated calls, including a
single call such as `Duration::from_secs(1)` after `use std::time::Duration;`.

When two types share a name, give the type most relevant to the module the
short name. Import the other type's parent, as in `time::Duration`, or use a
higher-level parent when it makes the origin clearer. Use the full path when a
shorter parent name is taken or misleading. Use an alias such as `StdDuration`
when it improves clarity, especially for repeated conflicts. Keep familiar
qualifications such as `io::Result` when they identify the error type.

This convention covers type references and associated calls. Free functions,
imports, re-exports and explicit trait disambiguation are outside its scope.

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
Use [#997](https://github.com/pamburus/termframe/issues/997) to assess a
resolved type-path check that can account for collisions. Which type deserves
the short name remains a review decision. Handle broader cleanup separately.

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

## Workflow

1. **Issue first.** Each problem or feature gets its own GitHub issue before work starts. If you discover an unrelated problem along the way, file a separate issue for it rather than fixing it in the same change.
2. **One change per pull request.** Unrelated fixes go into separate pull requests, each based on the latest `main`.
3. **One commit per pull request.** Amend the commit and force-push (`git push --force-with-lease`) instead of adding follow-up commits. After rebasing onto a newer `main`, check that the version bump, if the change needs one, is still part of the diff.
4. **Version bump.** A pull request that changes the product bumps the pre-release version once, as described in [Versioning](#versioning).
5. **Link the issue.** The pull request body says `Closes #<issue>`; the commit message uses a `Refs: #<issue>` footer.

## Versioning

termframe follows [Semantic Versioning](https://semver.org/) strictly. A version `x.y.z` means:

| Part | Bumped when the change | Examples |
| --- | --- | --- |
| Major `x` | breaks compatibility for existing users | removing or renaming a command-line option, changing the meaning of a configuration setting or the default output in a way existing setups depend on |
| Minor `y` | adds functionality in a backward-compatible way | a new option, configuration setting or output feature |
| Patch `z` | changes nothing users rely on beyond fixing it | bug fixes, performance improvements, `--help` text changes, build changes |

While the major version is `0`, a breaking change bumps the minor version instead of the major one, like a feature, and a fix still bumps the patch version. Moving to `1.0.0` is a deliberate decision made in a pull request of its own, which sets the version to `1.0.0-alpha.1` with `cargo set-version --package termframe 1.0.0-alpha.1`; no other change moves to it, so `just bump major` bumps the minor version while the major version is `0`.

A breaking change affects a supported user-facing interface, such as the command line, configuration or output. Rust modules and items in the unpublished crate are internal implementation details, even when declared `pub`. Changing them alone does not require a breaking-change marker.

Do not open issues or require adapters, migration guides, or compatibility
checks solely to preserve Rust source compatibility across revisions of the
unpublished crate. Test changes against the supported CLI, configuration,
and output behavior they affect. A Rust test can exercise that behavior
through internal APIs without freezing their signatures.

The commit type determines the level: `feat` is a minor change, a commit marked as breaking (`feat!:`, `fix!:` or a `BREAKING CHANGE:` footer) is a major change, and everything else is a patch change. A dependency update can also need a higher level because of its update type, as described in [Dependency updates](#dependency-updates).

### Changes that bump no version

A pull request bumps the version only when it changes the product, meaning what users get when they install termframe. These changes leave the version alone:

* documentation that isn't built into the program, such as the README, CONTRIBUTING.md and files under `doc/`
* repository tooling, such as the justfile, scripts, CI workflows and editor or linter configuration
* tests and test assets
* updates of development dependencies and of dependencies that only repository tooling uses, such as GitHub Actions, runner images and script dependencies

Changes to anything built into the program still bump the version, including the `--help` text, the embedded default configuration and updates of the dependencies built into it. Nothing is lost in releases: the release workflow handles changes that bump no version, as described in [Pre-release versions only](#pre-release-versions-only).

### Dependency updates

An update of a crate built into the program, through `Cargo.toml` or `Cargo.lock`, changes the product and bumps the version, so that the version always shows that a new build is coming. Build dependencies count as built in when the program embeds what they produce. The update type sets the lowest level of the bump:

* A patch update is at least a patch change.
* A minor or major update is at least a minor change, so it runs `just bump minor` even when its commit type alone would make it a patch change.
* An update that pins a dependency to a new Git revision has no update type and is at least a patch change.

When the commit type calls for a higher level, such as `feat` for an update that brings users a new feature, that level applies instead. [Pre-release versions only](#pre-release-versions-only) shows the version each level leads to.

Development dependencies aren't built into the program, so their updates bump nothing, like the tooling updates listed in [Changes that bump no version](#changes-that-bump-no-version).

### Dependency review

Keep termframe distributable under MIT and meet each dependency’s own
terms. Linux CI checks both Cargo workspaces with cargo-deny. The license
list in [deny.toml](deny.toml) covers common terms we accept automatically.
Other expressions and missing licenses produce warnings for manual review.
A passing check does not verify that distribution obligations are met.

For a warning, follow the inclusion graph to see how the crate is used.
Check shipped code and embedded build output separately from tools and
test dependencies. For an OR expression, identify an acceptable option.
For AND, check every required term. Record the choice and how to meet
notice, attribution or source requirements in the dependency PR. If the
terms are unclear, ask maintainers before adding the dependency or
expanding the list.

Duplicate versions also warn without failing CI. Prefer a compatible
update when available. Upstream constraints can require multiple versions,
so merging does not depend on eliminating duplicates.

### Bundled themes

Bundled themes are an exception to these guarantees. They are taken from [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes) and kept in sync with it automatically, and themes are added, changed, renamed and removed there too often to treat each change as breaking. Any release can add, change, rename or remove a bundled theme; only the default theme, `one-double`, which this project maintains itself, is guaranteed to stay available.

The weekly theme update bumps the version with `just bump minor` when it removes a theme, so that removals arrive only in a new minor version, and with `just bump` otherwise.

### Pre-release versions only

Pull requests only ever set pre-release versions (`x.y.z-alpha.N`). Release versions are set by the release workflow (`just release`), which drops the pre-release suffix, so `0.12.0-alpha.3` is released as `0.12.0`. Changes that bump no version, such as documentation or CI changes, can leave the previous release's version in place, and the workflow then releases the next patch version (`0.11.1` is released as `0.11.2`). It refuses to run when there is nothing new since the previous release. Never set a release version by hand.

The current version tells which release comes next: a pre-release `x.y.z-alpha.N` leads to `x.y.z`, and right after a release, `x.y.z` leads to `x.y.(z+1)`. A pull request moves to a new target only when its change needs a higher level than that next release provides. Run `just bump` with the level of the change, and it works out the new version:

| Change | Command | Current version | New version |
| --- | --- | --- | --- |
| Any | `just bump <level>` with the level of the change | pre-release `x.y.z-alpha.N` that already covers the change | `x.y.z-alpha.(N+1)` |
| Fix or other patch-level change | `just bump` | release version `x.y.z` (right after a release) | `x.y.(z+1)-alpha.1` |
| Feature | `just bump minor` | `x.y.z`, or `x.y.z-alpha.N` with `z >= 1` | `x.(y+1).0-alpha.1` |
| Breaking, major is `0` | `just bump major` | `0.y.z`, or `0.y.z-alpha.N` with `z >= 1` | `0.(y+1).0-alpha.1` |
| Breaking, major `>= 1` | `just bump major` | `x.y.z`, or `x.y.z-alpha.N` with `y >= 1` or `z >= 1` | `(x+1).0.0-alpha.1` |

For example, right after the `0.11.1` release, `just bump` for a fix sets the version to `0.11.2-alpha.1`, and `just bump minor` for a new feature sets it to `0.12.0-alpha.1`. With the version at `0.11.2-alpha.5`, `just bump` sets it to `0.11.2-alpha.6` and `just bump minor` to `0.12.0-alpha.1`. Once the version is `0.12.0-alpha.1`, both bump it to `0.12.0-alpha.2`, `0.12.0-alpha.3` and so on, until the release.

`just bump` only ever sets pre-release versions, and refuses a version that is neither a release nor an `alpha.N` pre-release. Its version rules are tested by `just test-scripts`, which `just ci` and the CI workflow run.

Each pull request that changes the product bumps the version exactly once, at the level of its most significant change. After rebasing onto a newer `main`, check the bump against the version on `main` again: if `main` has moved on, re-apply the rule to its version instead of keeping your old one.

## Platform-specific implementations

When shared Rust code needs different implementations by platform, put them in
platform-specific submodules such as `unix` and `windows`. Gate the module
declarations and imports with `#[cfg(...)]`, and import the selected submodule
as `imp`.

Give each implementation the same interface for the operations the parent
uses. Match names and signatures, and uphold the same caller-facing contract
for behavior, errors, and resource ownership. Keep platform checks and
platform-specific types inside the implementation modules so shared code can
call `imp` directly.

See [the terminal session module](src/term/session.rs) for an example.

Run `just check-platform-implementations` to lint platform conditionals and
direct references to `unix` and `windows` in the shared modules listed in that
recipe. Add new shared modules that use `imp` to the list. Builds for each
supported target check that the selected implementation satisfies the shared
call sites. Tests and review check the behavioral contract.

## Configuration schemas

The JSON schemas in `schema/json` are generated from the Rust deserialization types.
After changing a configuration field or constraint, run
`cargo run --locked -p generate-schemas` and commit the refreshed schemas.
CI checks that the published schemas match the generated ones.

## User guide

Run `python3 build/theme-gallery/test-publishing.py` with `act` and `yq`
to replay the Pages triggers locally without deploying.

GitHub Pages publishes after a successful Release run on the default branch
or after its release merge-back PR merges. For a documentation fix between
releases, run the workflow from main and leave the tag blank to use the
latest published release for the gallery.

```sh
gh workflow run theme-gallery.yml --ref main
```

Edit the Markdown chapters in [doc/guide](doc/guide/SUMMARY.md). With
[mdBook 0.5.4](https://github.com/rust-lang/mdBook/releases/tag/v0.5.4),
run `mdbook serve doc` for a live preview or `mdbook build doc` to write
the static site to `target/guide`. The GitHub Pages workflow publishes
the guide from main at `/termframe/` and the release gallery at
`/termframe/themes/`. Keep redirects for existing chapter URLs in `doc/book.toml`.

The live preview includes just the book. To follow gallery links locally,
build the book first, then run these commands on Unix with termframe on
your path. The generator requires a new output directory.

```sh
(
  set -e
  mdbook build doc
  preview=$(mktemp -d)
  trap 'rm -rf -- "$preview"' EXIT
  python3 build/theme-gallery/generate.py "$(command -v termframe)" "$preview/termframe" --guide target/guide
  python3 -m http.server 8000 --bind 127.0.0.1 --directory "$preview"
)
```

Open [the combined preview](http://127.0.0.1:8000/termframe/).

## Help screenshots

The README shows the output of `termframe --help` as screenshots in `doc/help-dark.svg` and `doc/help-light.svg`. A change that affects the help output, such as adding, removing or renaming a command-line option or changing its help text, must regenerate them with `just help` and commit the updated files in the same pull request.

## Tests

* Unit tests live in a separate `tests.rs` file in the directory of the module they test: `src/foo.rs` declares `#[cfg(test)] mod tests;`, and the tests go into `src/foo/tests.rs`. Do not write inline `mod tests { ... }` blocks.
* Files named `tests.rs` are excluded from coverage, so test code never affects coverage numbers.
* `src/main.rs` has no module directory of its own. Put logic that needs testing into a library module and test it there.
* Integration tests that run the `termframe` binary live in `tests/integration/`, with a module per area. Run the binary through [`Termframe::new`](tests/integration/support/termframe.rs), which overlays the bundled configuration with [local synthetic fonts](assets/test/input/fonts/offline.toml) and removes inherited `TERMFRAME_*` variables except `TERMFRAME_DEBUG_LOG*`.
  The helper sets `TERMFRAME_CONFIG_DIR` to a nonexistent directory on all platforms so the user's themes and window styles can't override the bundled ones.
  To test custom themes or window styles, set `TERMFRAME_CONFIG_DIR` to a temporary configuration directory as in [the theme tests](tests/integration/themes.rs).
  Like `tests.rs` files, integration tests are excluded from coverage.
* Golden tests render the inputs in `assets/test/input/*.ansi` and compare the result in dark and light mode with `assets/test/output/dark/*.svg` and `assets/test/output/light/*.svg`. They embed the local fonts so that checkout paths cannot affect the SVG. Regenerate the fixtures with `uv run --script assets/test/input/fonts/generate.py` after changing the generator or the icons in `lsd.ansi`.

If golden tests fail because SVG styles contain carriage returns, run
`git ls-files --eol templates` from the repository root. Older Windows
checkouts can show `w/crlf` even with `attr/text eol=lf` because pulling
the LF rule leaves unchanged templates on disk.

Move the `templates` directory outside the checkout as a backup, then run
`git restore --worktree -- templates` to recreate it from the index.
Check that each template now shows `w/lf`, reapply any local edits from
the backup with LF endings, and rerun `just test`.

## Coverage

Every changed line must be covered by tests. Before opening a pull request, run `just uncovered`, which measures coverage and lists changed lines that are not covered. It must report nothing.

## Evidence

Issues and pull requests include real output, not just a description of the expected result. For behavior that is visible in logs, run with debug logging enabled and include the relevant lines, before and after the change:

```sh
TERMFRAME_DEBUG_LOG=debug termframe ...
```

If some evidence cannot be collected, for example for a platform you have no access to, say so explicitly.

## Commit messages and pull requests

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/), for example `fix(fonts): load fonts from local files`. They are used to generate the changelog, so write them for users:

* Use the imperative mood and keep the title under 70 characters.
* Add a scope for the affected component when there is one.
* Describe what changes for the user, not how the code changed. Implementation details belong in code comments.
* For changes with no user-visible effect, such as CI, build or dependency updates, describe the technical change plainly.

Pull request titles follow the same format. The body briefly explains the change, links the issue and includes a verification checklist with the evidence described above.

### Recipe prerequisites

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
