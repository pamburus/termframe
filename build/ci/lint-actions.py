#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# dependencies = ["actionlint-py==1.7.12.25", "shellcheck-py==0.12.0.1"]
# ///
"""Check workflow expressions, embedded shell and tracked shell scripts."""

import subprocess

ACTIONLINT = ["actionlint", "-shellcheck", "shellcheck", "-pyflakes", ""]
WORKFLOW = """on: push
jobs:
  check:
    runs-on: ubuntu-24.04
    steps:
      - shell: bash -euo pipefail {0}
        run: |
          cat <(printf '%s' "$VALUE")
"""


def probe(workflow, expected=None):
    result = subprocess.run([*ACTIONLINT, "-oneline", "-"], input=workflow, text=True, capture_output=True, check=False)
    if result.returncode != int(expected is not None) or (expected and expected not in result.stdout):
        raise SystemExit(f"Unexpected actionlint result for {expected or 'clean Bash'}: {result.stdout}{result.stderr}")


def scan(command, paths):
    files = subprocess.check_output(["git", "ls-files", "-z", "--", *paths]).split(b"\0")[:-1]
    if not files:
        raise SystemExit(f"No tracked inputs for {command[0]}")
    print(f"{command[0]}: checking {len(files)} files", flush=True)
    status = subprocess.run([*command, *files], check=False).returncode
    if status == 1:
        print(f"{command[0]}: advisory findings", flush=True)
    elif status:
        raise SystemExit(f"{command[0]} failed with status {status}")


def main():
    probe(WORKFLOW)
    probe(WORKFLOW.replace('"$VALUE"', '$VALUE'), "SC2086")
    probe(WORKFLOW.replace("$VALUE", "${{ unknown.value }}"), "[expression]")
    print("Passed Bash, SC2086 and expression probes", flush=True)
    # This runner postdates the pinned actionlint label list.
    scan(
        [*ACTIONLINT, "-ignore", r'label "ubuntu-26\.04" is unknown'],
        [".github/workflows/*.yml", ".github/workflows/*.yaml"],
    )
    scan(["shellcheck", "--"], ["*.sh", "*.bash"])


if __name__ == "__main__":
    main()
