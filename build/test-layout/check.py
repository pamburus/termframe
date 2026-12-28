#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Trial the Rust test-layout rules from the repository root."""

import json
import os
import subprocess
import sys
from pathlib import Path

CONFIG = Path(__file__).with_name("sgconfig.yml")
VERSION = os.environ["AST_GREP_VERSION"]
ROOT_MODULE = """id: root-module
language: Rust
severity: hint
message: Root module
rule:
  kind: identifier
  inside:
    kind: mod_item
    field: name
    inside:
      kind: source_file
"""


def ast_grep(*args, **kwargs):
    return subprocess.run(
        ["uv", "tool", "run", "--isolated", "--from", f"ast-grep-cli=={VERSION}", "ast-grep", *args],
        text=True, **kwargs,
    )


def root_modules(*paths):
    result = ast_grep(
        "scan", "--inline-rules", ROOT_MODULE, "--json=compact", *paths,
        capture_output=True, check=True,
    )
    if result.stderr.strip():
        sys.exit(result.stderr.rstrip())
    return json.loads(result.stdout)


def duplicate_modules(library, binary):
    names = {match["text"].removeprefix("r#") for match in library}
    return [match for match in binary if match["text"].removeprefix("r#") in names]


def main():
    ast_grep("test", "--config", CONFIG, check=True)
    scan = ast_grep("scan", "--config", CONFIG, "src", "tools", "tests")
    if scan.returncode:
        return scan.returncode

    library = "src/lib.rs"
    binary = "src/main.rs"
    modules = root_modules(library, binary)
    duplicates = duplicate_modules(
        (match for match in modules if match["file"] == library),
        (match for match in modules if match["file"] == binary),
    )
    for match in duplicates:
        start = match["range"]["start"]
        end = match["range"]["end"]
        name = match["text"]
        print(
            f'{binary}:{start["line"] + 1}:{start["column"] + 1}-{end["column"] + 1}: '
            f'Replace the module declaration with imports from termframe::{name}.',
            file=sys.stderr,
        )
    return int(bool(duplicates))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, subprocess.CalledProcessError, ValueError) as error:
        sys.exit(str(error))
