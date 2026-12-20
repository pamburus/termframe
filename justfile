# Common settings

set lazy

fonts := "JetBrains Mono, Fira Code, Cascadia Code, Source Code Pro, Consolas, Menlo, Monaco, DejaVu Sans Mono, monospace"
tmp-themes-dir := ".tmp/themes"

# renovate: datasource=pypi depName=ast-grep-cli
ast-grep-version := "0.51.4"

# Previous version tag
previous-tag := shell("git tag -l \"v*.*.*\" --merged HEAD --sort=-version:refname | head -1")

# NixOS helpers

nix-files := "."
nix-docker-image := "termframe-nixos-helper"
nix-docker-base := """
    docker run --rm \
        -t \
        --platform=linux/$(uname -m) \
        --security-opt seccomp=unconfined \
        -v "$(pwd)":/etc/nixos \
        -w /etc/nixos \
        """
nix-docker := nix-docker-base + nix-docker-image + " "

# Recipes

[private]
default:
    @just --list

[doc('Build the project in debug mode')]
build *ARGS: (setup "cargo")
    cargo build {{ ARGS }}

[doc('Build the project in release mode')]
build-release *ARGS: (setup "cargo")
    cargo build --locked --release {{ ARGS }}

[doc('Run the application, example: `just run -- --help`')]
run *ARGS: (setup "cargo")
    cargo run {{ ARGS }}

[doc('Install binary and man pages')]
install: && install-man-pages (setup "cargo")
    cargo install --locked --path .

[doc('Build and publish new release')]
release: (setup "gh")
    gh workflow run -R pamburus/termframe release.yml --ref $(git branch --show-current)

[doc('Bump the version to the next pre-release for a change of the given level: patch, minor or major')]
bump level="patch": (setup "cargo-edit" "uv")
    scripts/bump-version.py {{ level }}

[doc('Show current version')]
version: (setup "cargo" "jq")
    @cargo metadata --format-version 1 | jq -r '.packages[] | select(.name == "termframe") | .version'

[doc('List changes since the previous release')]
[script]
changes since="auto": (setup "git-cliff" "bat" "gh" "jq" "cargo")
    set -euo pipefail
    since={{ if since == 'auto' { previous-tag } else { since } }}
    version=$(cargo metadata --format-version 1 | jq -r '.packages[] | select(.name == "termframe") | .version')
    GITHUB_REPO=pamburus/termframe \
    GITHUB_TOKEN=$(gh auth token) \
        git-cliff --tag "v${version:?}" "${since:?}..HEAD" \
        | bat -l md --paging=never

[doc('Show previous release tag')]
previous-tag:
    @{{ previous-tag }}

[doc('Run all CI checks locally')]
ci: check-schema check-help check-assets test test-scripts check-architecture check-platform-implementations lint coverage

[doc('Run tests for all packages in the workspace')]
test *ARGS: (setup "cargo")
    cargo test --all-targets --all-features --workspace {{ ARGS }}

[doc('Test the repository scripts')]
test-scripts: (setup "uv")
    scripts/test-bump-version.py
    scripts/test-coverage-diff-analysis.py
    scripts/test-theme-changes.py

[doc('Check Rust module dependencies (requires arch-lint)')]
check-architecture:
    python3 build/architecture/check.py

[doc('Check platform implementation boundaries with ast-grep')]
check-platform-implementations: (setup "uv")
    uvx --isolated --from "ast-grep-cli=={{ ast-grep-version }}" ast-grep test --config build/platform-lint/sgconfig.yml --skip-snapshot-tests
    uvx --isolated --from "ast-grep-cli=={{ ast-grep-version }}" ast-grep scan --config build/platform-lint/sgconfig.yml src/appdirs.rs src/cast/recorder.rs src/term/session.rs

[doc('Run the Rust linter (clippy)')]
lint *ARGS: (clippy ARGS)

[doc('Run the Rust linter (clippy)')]
clippy *ARGS: (setup "clippy")
    RUSTFLAGS=-Dwarnings CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets --all-features {{ ARGS }}

[doc('Check schema validation')]
check-schema: (setup "schema" "cargo")
    cargo run --locked -p generate-schemas -- --check
    tombi lint
    taplo check

[doc('Format all Rust and Nix files')]
fmt: fmt-rust fmt-nix fmt-toml
    @echo "✓ All files formatted successfully"

[doc('Format Rust code')]
fmt-rust: (setup "build-nightly")
    cargo +nightly fmt --all

[doc('Format Nix files')]
fmt-nix: (run-nixfmt nix-files)

[doc('Format TOML files')]
fmt-toml: (setup "schema")
    tombi format

[doc('Check formatting without applying changes (for CI)')]
fmt-check: fmt-check-rust fmt-check-nix
    @echo "✓ Formatting is correct"

[doc('Check Rust formatting')]
fmt-check-rust: (setup "build-nightly")
    @cargo +nightly fmt --all --check

[doc('Check Nix formatting')]
fmt-check-nix:
    @if command -v nix > /dev/null; then \
        nix fmt --check; \
    fi

[doc('Update dependencies')]
update *ARGS: (setup "cargo")
    cargo update {{ ARGS }}

[doc('Update themes')]
update-themes: (setup "cargo" "rsync")
    rm -fr "{{ tmp-themes-dir }}"
    git clone -n --depth=1 --filter=tree:0 https://github.com/mbadolato/iTerm2-Color-Schemes.git "{{ tmp-themes-dir }}"
    cd "{{ tmp-themes-dir }}" && git sparse-checkout set --no-cone /termframe && git checkout
    rsync -a --delete "{{ tmp-themes-dir }}"/termframe/ assets/themes/ --exclude-from=assets/themes/.rsync-exclude
    rm -fr "{{ tmp-themes-dir }}"
    cargo tidy-themes

[doc('Tidy themes')]
tidy-themes *ARGS: (setup "cargo")
    cargo tidy-themes -- {{ ARGS }}

[doc('Install man pages')]
install-man-pages: (setup "cargo")
    mkdir -p ~/share/man/man1
    cargo run --release --locked -- --config - --man-page >~/share/man/man1/termframe.1
    @echo $(tput bold)$(tput setaf 3)note:$(tput sgr0) ensure $(tput setaf 2)~/share/man$(tput sgr0) is added to $(tput setaf 2)MANPATH$(tput sgr0) environment variable

[doc('Generate help page screenshots')]
help: (help-for "dark") (help-for "light")

[private]
help-for mode: (build "--locked")
    # The caller's environment and configuration must not change the screenshots
    env -i HOME="$HOME" PATH="$PATH" target/debug/termframe \
        --config - \
        --title 'termframe --help' \
        --mode {{ mode }} \
        -o doc/help-{{ mode }}.svg \
        -W 107 -H auto \
        -- ./target/debug/termframe --config - --help

[doc('Check that the help screenshots match the current command-line options')]
check-help: help
    @git diff --quiet -- doc/help-dark.svg doc/help-light.svg || { \
        git diff --stat -- doc/help-dark.svg doc/help-light.svg; \
        echo "error: the help screenshots are out of date; run 'just help' and commit doc/help-dark.svg and doc/help-light.svg" >&2; \
        exit 1; \
    }

[doc('Check that the build leaves the committed assets as they are')]
check-assets: (setup "cargo")
    cargo build --workspace
    @git diff --quiet -- assets || { \
        git diff --stat -- assets; \
        echo "error: the build changed the assets; build the project and commit the changes under assets" >&2; \
        exit 1; \
    }

[doc('Generate sample screenshots')]
sample: (sample-for "dark") (sample-for "light")

[private]
sample-for mode: (setup "cargo")
    cargo run --locked -- \
        --config - \
        -W 79 -H 24 \
        --embed-fonts true \
        --font-family "{{ fonts }}" \
        --mode {{ mode }} \
        --title "termframe sample" \
        --output doc/sample-{{ mode }}.svg \
        ./scripts/sample {{ mode }}

[doc('Generate color table screenshot')]
color-table theme mode: (setup "cargo")
    cargo run --locked -- \
        --config - \
        -W 80 -H 40 \
        --embed-fonts true \
        --font-family "{{ fonts }}" \
        --mode {{ kebabcase(mode) }} \
        --theme "{{ kebabcase(theme) }}" \
        --bold-is-bright true \
        --bold-font-weight normal \
        --title "{{ theme }} ({{ mode }})" \
        --output doc/color-table-{{ kebabcase(theme) }}-{{ kebabcase(mode) }}.svg \
        ./scripts/color-table.sh

[doc('Collect code coverage')]
coverage: (setup "coverage")
    build/ci/coverage.sh

[doc('Show uncovered changed lines comparing to {{base}}')]
uncovered base="origin/main": (setup "coverage")
    @scripts/coverage-diff-analysis.py -q --ide-links {{ base }}

[doc('Update Nix flakes')]
update-nix: (run-nix "flake" "update")

# Helper function to run a command locally or in Docker if not installed
[private]
nix-run-local-or-docker docker cmd *args:
    #!/usr/bin/env bash
    set -euo pipefail
    if command -v {{ cmd }} >/dev/null 2>&1; then
        {{ cmd }} {{ args }}
    else
        just build-nix-docker-image
        {{ docker }} {{ cmd }} {{ args }}
    fi

# Helper function to run nix commands locally or in Docker
[private]
run-nix *args: (nix-run-local-or-docker nix-docker "nix" args)

# Helper function to run nixfmt commands locally or in Docker
[private]
run-nixfmt *args: (nix-run-local-or-docker nix-docker "nixfmt" args)

# Helper function to build NixOS docker image
[private]
build-nix-docker-image:
    docker build -t {{ nix-docker-image }} build/docker/nix

[private]
setup *tools:
    @contrib/bin/setup.sh {{ tools }}
