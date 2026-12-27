# Scripts

This directory contains development tools for the termframe project.

## bump-version.py

The [uv](https://docs.astral.sh/uv/) script behind `just bump`; see [Versioning](../doc/guidelines/versioning.md) for its rules and `--help` for its usage. Its tests are in [`test-bump-version.py`](test-bump-version.py), run by `just test-scripts`.

## dependency-version.py

Renovate and security updates run this script to bump the version when the normal or build dependencies of termframe change. Renovate records the update type in the branch prefix. Security fixes use the resolved versions. CI checks both Cargo files against the same base and [versioning rules](../doc/guidelines/versioning.md#dependency-updates).

## theme-changes.py

The [uv](https://docs.astral.sh/uv/) script behind the theme update workflow: it tells the level for `just bump` from the deleted themes and writes the pull request body listing the added, updated and deleted themes; see `--help` for its usage. Its tests are in [`test-theme-changes.py`](test-theme-changes.py), run by `just test-scripts`.

## coverage-diff-analysis.py

Run `just uncovered` before opening a PR. The recipe runs `just coverage`
and compares the current working tree with `origin/main`. To choose
another base, use `just uncovered main` or pass a commit ID.

The comparison includes staged and unstaged changes to tracked files.
It leaves your branch and working tree in place. A successful check with
no uncovered changes prints nothing. If it lists file locations, add
tests for those lines and repeat the check.
