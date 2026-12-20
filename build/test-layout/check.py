#!/usr/bin/env python3
"""Trial the Rust test-layout rules from the repository root."""

import json
import subprocess
import sys
from pathlib import Path

CONFIG = Path(__file__).with_name("sgconfig.yml")
VERSION = "ast-grep 0.51.4"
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
    return subprocess.run(["ast-grep", *args], text=True, **kwargs)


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
    version = ast_grep("--version", stdout=subprocess.PIPE, check=True).stdout.strip()
    if version != VERSION:
        sys.exit(f"Expected {VERSION}, found {version}")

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
