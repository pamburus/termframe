# Choose a version bump

termframe follows [Semantic Versioning](https://semver.org/) strictly. A version `x.y.z` means:

| Part | Bumped when the change | Examples |
| --- | --- | --- |
| Major `x` | starting at 1.0, breaks compatibility for existing users | removing or renaming a command-line option, changing the meaning of a configuration setting or the default output in a way existing setups depend on |
| Minor `y` | covers breaking changes during 0.x or adds functionality in a backward-compatible way | a new option, configuration setting or output feature |
| Patch `z` | makes compatible changes to existing behavior (`change`), fixes defects or improves performance | bug fixes, performance improvements, `--help` text changes, build changes |

While the major version is `0`, a breaking change bumps the minor version instead of the major one, like a feature, and a fix still bumps the patch version. Moving to `1.0.0` is a deliberate decision made in a pull request of its own, which sets the version to `1.0.0-alpha.1` with `cargo set-version --package termframe 1.0.0-alpha.1`; no other change moves to it, so `just bump major` bumps the minor version while the major version is `0`.

A breaking change affects a supported user-facing interface, such as the command line, configuration or output. Rust modules and items in the unpublished crate are internal implementation details, even when declared `pub`. Changing them alone does not require a breaking-change marker.

Do not open issues or require adapters, migration guides, or compatibility
checks solely to preserve Rust source compatibility across revisions of the
unpublished crate. Test changes against the supported CLI, configuration,
and output behavior they affect. A Rust test can exercise that behavior
through internal APIs without freezing their signatures.

The commit type determines the level: `feat` is a minor change, a commit marked as breaking (`feat!:`, `fix!:` or a `BREAKING CHANGE:` footer) is a major change, and everything else is a patch change. A dependency update can also need a higher level because of its update type, as described in [Dependency updates](#dependency-updates).

## Changes that bump no version

A pull request bumps the version only when it changes the product, meaning what users get when they install termframe. These changes leave the version alone:

* documentation that isn't built into the program, such as the README, CONTRIBUTING.md and files under `doc/`
* repository tooling, such as the justfile, scripts, CI workflows and editor or linter configuration
* tests and test assets
* updates of development dependencies and of dependencies that only repository tooling uses, such as GitHub Actions, runner images and script dependencies

Changes to anything built into the program still bump the version, including the `--help` text, the embedded default configuration and updates of the dependencies built into it. Nothing is lost in releases: the release workflow handles changes that bump no version, as described in [Pre-release versions only](#pre-release-versions-only).

## Dependency updates

An update of a crate built into the program, through `Cargo.toml` or `Cargo.lock`, changes the product and bumps the version, so that the version always shows that a new build is coming. Build dependencies count as built in when the program embeds what they produce. The update type sets the lowest level of the bump:

* A patch update is at least a patch change.
* A minor or major update is at least a minor change, so it runs `just bump minor` even when its commit type alone would make it a patch change.
* An update that pins a dependency to a new Git revision has no update type and is at least a patch change.

When the commit type calls for a higher level, such as `feat` for an update that brings users a new feature, that level applies instead. [Pre-release versions only](#pre-release-versions-only) shows the version each level leads to.

Development dependencies aren't built into the program, so their updates bump nothing, like the tooling updates listed in [Changes that bump no version](#changes-that-bump-no-version).

## Dependency review

Keep termframe distributable under MIT and meet each dependency’s own
terms. Linux CI checks both Cargo workspaces with cargo-deny. The license
list in [deny.toml](../../deny.toml) covers common terms we accept automatically.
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

## Bundled themes

Bundled themes are an exception to these guarantees. They are taken from [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes) and kept in sync with it automatically, and themes are added, changed, renamed and removed there too often to treat each change as breaking. Any release can add, change, rename or remove a bundled theme; only the default theme, `one-double`, which this project maintains itself, is guaranteed to stay available.

The weekly theme update bumps the version with `just bump minor` when it removes a theme, so that removals arrive only in a new minor version, and with `just bump` otherwise.

## Pre-release versions only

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
