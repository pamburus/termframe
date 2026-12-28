#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Apply or check the termframe version for an automated Cargo update."""

import argparse
import subprocess
import tomllib
from collections import Counter
from pathlib import Path
from tempfile import TemporaryDirectory

type Edge = tuple[str, str, str, str]


def built_crates(directory: Path) -> set[Edge]:
    """Include platform-specific crates and embedded build inputs, excluding dev and tool roots."""
    result = subprocess.run(
        [
            "cargo", "tree", "--color", "never", "--locked", "--target", "all", "--all-features",
            "--package", "termframe", "--edges", "normal,build", "--prefix", "depth", "--format", " {p}",
        ],
        cwd=directory, check=True, stdout=subprocess.PIPE, text=True,
    )
    return parse_tree(result.stdout, directory.resolve())


def parse_tree(tree: str, root: Path) -> set[Edge]:
    """Keep incoming edges so an update to a version already in the tree is visible."""
    crates = set()
    parents: list[str] = []
    for line in tree.splitlines():
        depth_text, name, package = line.removesuffix(" (*)").split(" ", 2)
        depth = int(depth_text)
        version, _, source = package.partition(" ")
        if depth:
            # Cargo displays local workspace members with absolute paths.
            source = source.replace(str(root), ".")
            crates.add((parents[depth - 1], name, version, source))
        # Distinguish parallel parents until unchanged edges have been removed.
        # Only the root's own version is irrelevant to the comparison.
        parents[depth:] = [f"{name} {version} {source}" if depth else name]
    if not crates:
        raise ValueError("cargo tree returned no built dependencies")
    return crates


def release_line(version: str) -> str:
    return ".".join(version.split(".")[:2])


def release_lines(edges: set[Edge]) -> dict[tuple[str, str, str], Counter[str]]:
    lines = {}
    for parent, name, version, source in edges:
        # Match parent patch updates without merging parallel parent release lines.
        parent_name, _, package = parent.partition(" ")
        parent_version, _, origin = package.partition(" ")
        key = (f"{parent_name} {release_line(parent_version)} {origin}", name, source)
        lines.setdefault(key, Counter())[release_line(version)] += 1
    return lines


def bump_level(before: set[Edge], after: set[Edge], branch: str) -> str | None:
    """Renovate groups by update type. Security fixes have only resolved versions."""
    if before == after:
        return None
    if branch.startswith("renovate/cargo-minor-"):
        return "minor"
    if branch.startswith("renovate/cargo-patch-"):
        return "patch"

    # A security fix can update several parallel versions of the same crate.
    # Match patch changes within their release lines before looking for a minor change.
    old_lines = release_lines(before - after)
    new_lines = release_lines(after - before)
    for key in old_lines.keys() & new_lines.keys():
        if old_lines[key] - new_lines[key] and new_lines[key] - old_lines[key]:
            return "minor"
    return "patch"


def manifest_version(directory: Path) -> str:
    return tomllib.loads((directory / "Cargo.toml").read_text())["package"]["version"]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["apply", "check"])
    parser.add_argument("base")
    parser.add_argument("branch")
    args = parser.parse_args()

    with TemporaryDirectory() as directory:
        base = Path(directory)
        archive = subprocess.check_output(["git", "archive", args.base, "Cargo.toml", "Cargo.lock", "src", "tools", "build"])
        subprocess.run(["tar", "-x", "-C", directory], input=archive, check=True)
        current = manifest_version(base)
        level = bump_level(built_crates(base), built_crates(Path.cwd()), args.branch)

    expected = current
    if level:
        bump = ["scripts/bump-version.py", "--from", current, level]
        expected = subprocess.check_output([*bump, "--dry-run"], text=True).strip()
        if args.mode == "apply" and manifest_version(Path.cwd()) != expected:
            subprocess.run(bump, check=True)

    actual = manifest_version(Path.cwd())
    packages = tomllib.loads(Path("Cargo.lock").read_text())["package"]
    locked = next(p["version"] for p in packages if p["name"] == "termframe" and "source" not in p)
    print(f"Dependency update: base={current} level={level} expected={expected} manifest={actual} lockfile={locked}")
    if actual != expected or locked != expected:
        raise SystemExit("Incorrect dependency update version. Regenerate the update from the latest base.")


if __name__ == "__main__":
    main()
