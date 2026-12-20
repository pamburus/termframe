"""Report the kinds of files changed by a pull request."""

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
    b"doc/release-note-check.md",
    b"scripts/README.md",
}

RELEASE_AND_SECURITY_TOOLS = {
    b"build/ci/generate-release-notes.sh",
    b"build/ci/release-note-check.py",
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


def classify(base, head):
    if any(not re.fullmatch(r"[0-9a-f]{40}", sha) for sha in (base, head)):
        return None
    if git("rev-parse", "--is-shallow-repository") != b"false\n":
        return None
    merge_bases = git("merge-base", "--all", base, head).splitlines()
    if len(merge_bases) != 1:
        return None

    # Treat renames as a deletion and an addition. Keep paths as bytes so
    # quoting, newlines and non-UTF-8 filenames cannot affect classification.
    paths = git(
        "diff", "--no-ext-diff", "--no-renames", "--no-relative", "--name-only", "-z",
        merge_bases[0].decode("ascii"), head, "--",
    )
    if not paths:
        return []
    if not paths.endswith(b"\0"):
        return None
    return sorted({path_kind(path) for path in paths[:-1].split(b"\0")})


if __name__ == "__main__":
    if len(sys.argv) == 3:
        try:
            kinds = classify(*sys.argv[1:])
            if kinds is not None:
                print("kinds=" + json.dumps(kinds, separators=(",", ":")))
        except (OSError, subprocess.CalledProcessError):
            print("Could not classify PR paths.", file=sys.stderr)
