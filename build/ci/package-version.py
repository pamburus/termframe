# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Read a manifest from stdin or verify a theme update in the checkout."""

import sys
import tomllib
from pathlib import Path

if len(sys.argv) == 1:
    print(tomllib.load(sys.stdin.buffer)["package"]["version"])
    sys.exit()

expected, = sys.argv[1:]
version = tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"]
packages = tomllib.loads(Path("Cargo.lock").read_text())["package"]
locked_version = next(package["version"] for package in packages if package["name"] == "termframe")

print(f"Theme update: manifest={version} lockfile={locked_version}")
if version != expected or locked_version != expected:
    raise SystemExit("Theme updates need a version bump in both Cargo files. Run Update themes again from the latest main.")
