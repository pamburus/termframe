#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# dependencies = ["semver==3.2.2"]
# ///
"""Bumps the termframe version to the next alpha pre-release of the release that a change of the given level needs.

The level is that of the change, as CONTRIBUTING.md describes: `patch`, `minor` or `major`. When the current
pre-release already leads to a release of that level or higher, only its alpha number goes up (`1.2.0-alpha.3`
becomes `1.2.0-alpha.4` for any level but `major`). Otherwise the version moves to the first alpha of the next
release of that level (`1.1.2-alpha.5` becomes `1.2.0-alpha.1` for `minor`). While the major version is 0, `major`
bumps like `minor`. The result is always a pre-release: release versions are set by the release workflow alone.
"""

import argparse
import json
import subprocess
import sys

from semver import Version

PACKAGE = "termframe"
LABEL = "alpha"
LEVELS = ("patch", "minor", "major")


class BumpError(Exception):
    """A version that cannot be read, or that the rules do not allow to bump to a pre-release."""


def is_alpha(prerelease: str) -> bool:
    """Tell whether a pre-release is `alpha.N`."""
    match prerelease.split("."):
        case [label, number]:
            return label == LABEL and number.isdecimal()
        case _:
            return False


def next_prerelease(current: Version, level: str) -> Version:
    """Return the next alpha pre-release of the release that a change of the given level needs."""
    if current.build is not None or (current.prerelease is not None and not is_alpha(current.prerelease)):
        msg = f"cannot bump {current}: only release versions and {LABEL}.N pre-releases can be bumped"
        raise BumpError(msg)
    if level == "major" and current.major == 0:
        # While the major version is 0, a breaking change bumps the minor version; moving to 1.0.0 is a decision of
        # its own, see CONTRIBUTING.md.
        level = "minor"

    # A release version is always below its next version, so only a pre-release can already lead to the target.
    target = current.next_version(level)
    base = current if target == current.finalize_version() else target
    return base.bump_prerelease(LABEL)


def current_version() -> Version:
    """Read the version of the package from `cargo metadata`."""
    try:
        output = subprocess.run(
            ["cargo", "metadata", "--no-deps", "--format-version", "1"],
            check=True,
            stdout=subprocess.PIPE,
            encoding="utf-8",
        ).stdout
    except subprocess.CalledProcessError as error:
        msg = f"cargo metadata failed with exit code {error.returncode}"
        raise BumpError(msg) from error
    except OSError as error:
        msg = f"cannot run cargo metadata: {error}"
        raise BumpError(msg) from error
    versions = [package["version"] for package in json.loads(output)["packages"] if package["name"] == PACKAGE]
    if not versions:
        msg = f"package {PACKAGE} not found in cargo metadata"
        raise BumpError(msg)
    try:
        return Version.parse(versions[0])
    except ValueError as error:
        msg = f"invalid {PACKAGE} version in cargo metadata: {versions[0]!r}"
        raise BumpError(msg) from error


def main() -> None:
    """Bump the version in Cargo.toml and Cargo.lock, or print the bumped version."""
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("level", choices=LEVELS, help="level of the change")
    parser.add_argument("--from", dest="current", type=Version.parse, help="bump this version instead of the package's")
    parser.add_argument("--dry-run", action="store_true", help="print the new version instead of setting it")
    args = parser.parse_args()

    try:
        version = next_prerelease(args.current or current_version(), args.level)
    except BumpError as error:
        sys.exit(f"error: {error}")
    if args.dry_run:
        print(version)
    else:
        subprocess.run(["cargo", "set-version", "--package", PACKAGE, str(version)], check=True)


if __name__ == "__main__":
    main()
