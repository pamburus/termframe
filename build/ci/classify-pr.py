#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# dependencies = ["PyYAML==6.0.3"]
# ///
"""Report the kinds of files changed by a pull request."""

from functools import cache
import json
import re
import subprocess
import sys

DOCUMENTATION = {
    b"AGENTS.md",
    b"CONTRIBUTING.md",
    b"README.md",
    b"build/architecture/README.md",
    b"build/test-layout/README.md",
    b"doc/clippy-policy.md",
    b"doc/guidelines/assets.md",
    b"doc/guidelines/ci.md",
    b"doc/guidelines/commits.md",
    b"doc/guidelines/development.md",
    b"doc/guidelines/fixes.md",
    b"doc/guidelines/lint.md",
    b"doc/guidelines/release-notes.md",
    b"doc/guidelines/rust.md",
    b"doc/guidelines/versioning.md",
    b"doc/release-note-check.md",
    b"scripts/README.md",
}

RELEASE_AND_SECURITY_TOOLS = {
    b"build/ci/generate-release-notes.sh",
    b"build/ci/advisory-snapshot.py",
    b"build/ci/evaluate-release.py",
    b"build/ci/release-controls.json",
    b"build/ci/release-examples.jsonl",
    b"build/ci/releaseadvice.py",
    b"build/ci/release-note-check.py",
    b"build/ci/check-release.py",
    b"build/ci/releasemetadata.py",
    b"build/ci/test-release-gate.sh",
    b"build/ci/test-release-metadata.py",
    b"build/ci/release-notes.py",
    b"build/ci/test-release-replay.py",
    b"build/ci/test-release-regressions.py",
    b"build/ci/security-update.sh",
    b"build/ci/test-release-note-check.py",
    b"build/ci/test-release-notes.sh",
    b"build/ci/test-security-update.sh",
}

# Exact paths take precedence over directories. In particular, generated
# screenshots under doc/ are assets, and nested Cargo files are build inputs.
EXACT_KINDS = {
    **dict.fromkeys(DOCUMENTATION, "documentation"),
    **dict.fromkeys(RELEASE_AND_SECURITY_TOOLS, "release-and-security-tooling"),
    b"Cross.toml": "build-configuration",
    b"askama.toml": "build-configuration",
    b"justfile": "build-tooling",
    b"flake.nix": "nix",
    b"flake.lock": "nix",
    b"rust-toolchain.toml": "cargo",
}
DIRECTORY_KINDS = {
    b".cargo/": "cargo",
    b".github/actions/": "actions",
    b".github/workflows/": "workflows",
    b"assets/": "assets",
    b"build/": "build-tooling",
    b"crates/": "rust",
    b"doc/": "assets",
    b"nix/": "nix",
    b"schema/": "schemas",
    b"scripts/": "build-tooling",
    b"src/": "rust",
    b"templates/": "templates",
    b"tests/": "tests",
    b"tools/": "build-tooling",
}


def path_kind(path):
    if path in EXACT_KINDS:
        return EXACT_KINDS[path]
    if path.rsplit(b"/", 1)[-1] in (b"Cargo.toml", b"Cargo.lock"):
        return "cargo"
    return next(
        (kind for prefix, kind in DIRECTORY_KINDS.items() if path.startswith(prefix)),
        "other",
    )


def git(*args):
    return subprocess.check_output(["git", *args])


def snapshot(revision):
    # The mode check excludes executable-bit changes and symlinks.
    entries = {}
    for entry in git("ls-tree", "-r", "-z", revision, "--", ".github").split(b"\0"):
        if entry:
            metadata, path = entry.split(b"\t", 1)
            entries[path] = metadata.split()

    @cache
    def read(path):
        mode, kind, oid = entries[path.encode()]
        if (mode, kind) != (b"100644", b"blob"):
            raise ValueError("Expected a regular YAML file")
        return git("cat-file", "blob", oid).decode("utf-8")

    return entries, read


def changed_paths(base, head):
    # Treat renames as a deletion and an addition. Keep paths as bytes so
    # quoting, newlines and non-UTF-8 filenames cannot affect classification.
    paths = git(
        "diff", "--no-ext-diff", "--no-renames", "--no-relative", "--name-only", "-z",
        base, head, "--",
    )
    if not paths:
        return []
    if not paths.endswith(b"\0"):
        return None
    return paths[:-1].split(b"\0")


def classify(base, head, merge=None):
    revisions = (base, head, merge) if merge is not None else (base, head)
    if any(not re.fullmatch(r"[0-9a-f]{40}", sha) for sha in revisions):
        return None
    if git("rev-parse", "--is-shallow-repository") != b"false\n":
        return None
    merge_bases = git("merge-base", "--all", base, head).splitlines()
    if len(merge_bases) != 1:
        return None

    merge_base = merge_bases[0].decode("ascii")
    paths = changed_paths(merge_base, head)
    if paths is None:
        return None
    kinds = {path_kind(path) for path in paths}
    if kinds and kinds <= {"actions", "workflows"}:
        if merge is not None:
            # CI executes the synthetic merge tree, which can gain callers
            # from the current base after the PR branch diverges.
            parents = git("rev-list", "--parents", "-n", "1", merge).split()
            if parents != [sha.encode("ascii") for sha in (merge, base, head)]:
                return sorted(kinds), None
            if changed_paths(base, merge) != paths:
                return sorted(kinds), None
        elif merge_base != base:
            return sorted(kinds), None

        from pins import pin_changes

        _, before = snapshot(base)
        entries, after = snapshot(merge or head)
        jobs = pin_changes(
            [path.decode("utf-8", errors="surrogateescape") for path in paths],
            before,
            after,
            {path.decode("utf-8", errors="surrogateescape") for path in entries},
        )
        if jobs is not None:
            return ["action-pins"], jobs
    return sorted(kinds), None


if __name__ == "__main__":
    if len(sys.argv) in (3, 4):
        try:
            result = classify(*sys.argv[1:])
            if result is not None:
                kinds, jobs = result
                print("kinds=" + json.dumps(kinds, separators=(",", ":")))
                if jobs is not None:
                    print("pin_jobs=" + json.dumps(jobs, separators=(",", ":")))
        except (ImportError, OSError, subprocess.CalledProcessError):
            print("Could not classify PR paths.", file=sys.stderr)
