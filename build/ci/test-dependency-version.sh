#!/bin/bash
# Exercise both workflow modes against a locked workspace of local crates.
set -euo pipefail

fixture=$(mktemp -d)
trap 'rm -rf "$fixture"' EXIT
mkdir -p "$fixture/scripts"
cp scripts/{dependency-version,bump-version}.py "$fixture/scripts"
cd "$fixture"
git init -q
mkdir -p src build
touch src/lib.rs build/build.rs
cat > Cargo.toml <<'TOML'
[package]
name = "termframe"
version = "0.11.2-alpha.3"
edition = "2024"
build = "build/build.rs"

[workspace]
members = ["tools/*"]

[dependencies]
runtime = { path = "tools/runtime" }

[build-dependencies]
embedded = { path = "tools/embedded" }

[dev-dependencies]
testing = { path = "tools/testing" }
TOML

crate() {
  mkdir -p "tools/$1/src"
  touch "tools/$1/src/lib.rs"
  cat > "tools/$1/Cargo.toml" <<TOML
[package]
name = "$1"
version = "$2"
edition = "2024"
TOML
}

for name in runtime embedded testing unrelated; do
  crate "$name" 1.0.0
done
cargo generate-lockfile --offline
git add Cargo.toml Cargo.lock build src tools
base=$(git write-tree)

crate testing 1.1.0
crate unrelated 2.0.0
cargo generate-lockfile --offline
scripts/dependency-version.py check "$base" renovate/cargo-minor-dev

crate embedded 1.0.1
cargo generate-lockfile --offline
cp Cargo.lock original.lock
branch=renovate/cargo-minor-embedded
if scripts/dependency-version.py check "$base" "$branch"; then
  echo "Accepted a missing version bump" >&2
  exit 1
fi
git diff --exit-code -- Cargo.toml
cmp Cargo.lock original.lock
scripts/dependency-version.py apply "$base" "$branch"
scripts/dependency-version.py check "$base" "$branch"
grep -Fx 'version = "0.12.0-alpha.1"' Cargo.toml
grep -Fx 'version = "0.12.0-alpha.1"' Cargo.lock
