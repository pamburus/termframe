set positional-arguments
set shell := ["cargo", "run", "--quiet", "--locked", "--manifest-path", "tools/tasks/Cargo.toml", "--"]

# renovate: datasource=pypi depName=ast-grep-cli
ast-grep-version := "0.51.4"
export AST_GREP_VERSION := ast-grep-version

# renovate: datasource=crate depName=arch-lint-cli
arch-lint-version := "0.13.1"
export ARCH_LINT_VERSION := arch-lint-version

# renovate: datasource=npm depName=markdownlint-cli2
markdownlint-version := "0.25.0"
export MARKDOWNLINT_VERSION := markdownlint-version

# renovate: datasource=pypi depName=ruff
ruff-version := "0.17.8"
export RUFF_VERSION := ruff-version

[private]
default:
    @list

[doc('Build the project in debug mode')]
build *ARGS:
    @build

[doc('Build the project in release mode')]
build-release *ARGS:
    @build-release

[doc('Run the application, example: `just run -- --help`')]
run *ARGS:
    @run

[doc('Install binary and man pages')]
install: && install-man-pages
    @install

[doc('Build and publish new release')]
release:
    @release

[doc('Bump the version to the next pre-release for a change of the given level: patch, minor or major')]
bump level="patch":
    @bump

[doc('Show current version')]
version:
    @version

[doc('List changes since a release or between tags (FROM..TO)')]
changes since="auto":
    @changes

[doc('Test and scan Rust test layout')]
test-layout:
    @test-layout

[doc('Evaluate advisory release-note checks against historical examples')]
evaluate-release:
    @evaluate-release

[doc('Test release metadata validation')]
test-release-metadata:
    @test-release-metadata

[private]
validate-regressions range="origin/main..HEAD":
    @validate-regressions

[doc('Show previous release tag')]
previous-tag:
    @previous-tag

[doc('Run the portable CI checks locally')]
ci: check-schema check-screenshots check-assets test-docs test-scripts check-architecture check-platform-implementations lint-all coverage

[doc('Run workspace tests with Nextest')]
test *ARGS:
    @test

[doc('Run workspace doctests')]
test-docs:
    @test-docs

[doc('Test the repository scripts')]
test-scripts:
    @test-scripts

[doc('Check Rust module dependencies with arch-lint')]
check-architecture:
    @check-architecture

[doc('Check platform implementation boundaries with ast-grep')]
check-platform-implementations:
    @check-platform-implementations

[doc('Run the Rust linter (clippy)')]
lint *ARGS:
    @clippy

[doc('Run the Rust linter (clippy)')]
clippy *ARGS:
    @clippy

[doc('Run Clippy and platform-neutral lint checks')]
lint-all: lint lint-portable

[doc('Run platform-neutral lint checks')]
lint-portable: fmt-check-rust lint-toml lint-markdown lint-python

[doc('Check repository scripts with Ruff')]
lint-python:
    @lint-python

[doc('Validate TOML')]
lint-toml: check-tombi check-taplo

[doc('Lint Markdown')]
lint-markdown:
    @lint-markdown

[doc('Check schema validation')]
check-schema: check-generated-schemas check-tombi check-taplo

[private]
check-generated-schemas:
    @check-generated-schemas

[doc('Lint TOML with Tombi')]
check-tombi:
    @check-tombi

[doc('Validate TOML with Taplo')]
check-taplo:
    @check-taplo

[doc('Format Rust and TOML files')]
fmt: fmt-rust fmt-toml
    @fmt

[doc('Format Rust code')]
fmt-rust:
    @fmt-rust

[doc('Format Nix files')]
fmt-nix:
    @fmt-nix

[doc('Format TOML files')]
fmt-toml:
    @fmt-toml

[doc('Check formatting without applying changes (for CI)')]
fmt-check: fmt-check-rust fmt-check-nix
    @fmt-check

[doc('Check Rust formatting')]
fmt-check-rust:
    @fmt-check-rust

[doc('Check Nix formatting')]
fmt-check-nix:
    @fmt-check-nix

[doc('Update dependencies')]
update *ARGS:
    @update

[doc('Update themes')]
update-themes:
    @update-themes

[doc('Tidy themes')]
tidy-themes *ARGS:
    @tidy-themes

[doc('Install man pages')]
install-man-pages:
    @install-man-pages

[doc('Generate help page screenshots')]
help: (help-for "dark") (help-for "light")

[private]
help-for mode: (build "--locked")
    @help-for

[doc('Check that the help screenshots match the current command-line options')]
check-help: (build "--locked")
    @check-help

[doc('Generate the animated README screenshots')]
dusk: (build "--locked")
    @dusk

[doc('Regenerate the README screenshots')]
screenshots: help sample dusk

[doc('Check the generated README screenshots')]
check-screenshots: (build "--locked")
    @check-screenshots

[doc('Check that the build leaves the committed assets as they are')]
check-assets:
    @check-assets

[doc('Generate sample screenshots')]
sample: (sample-for "dark") (sample-for "light")

[private]
sample-for mode: (build "--locked")
    @sample-for

[doc('Generate color table screenshot')]
color-table theme mode:
    @color-table

[doc('Collect code coverage')]
coverage:
    @coverage

[doc('Show uncovered changed lines comparing to {{base}}')]
uncovered base="origin/main":
    @uncovered

[doc('Update Nix flakes')]
update-nix:
    @update-nix

[private]
build-nix-docker-image:
    @build-nix-docker-image

[private]
setup *tools:
    @setup

[doc('Check the published and local installation guide')]
test-guide:
    @test-guide

[doc('Build the user guide')]
guide-build:
    @guide-build

[doc('Serve the user guide with live reload')]
guide:
    @guide

[doc('Serve the guide and theme gallery together')]
preview:
    @preview

[doc('Test pull request classification')]
test-classifier:
    @test-classifier

[doc('Compare advisory Rust import diagnostics')]
test-imports:
    @test-imports

[doc('Check workflows and shell scripts')]
lint-actions:
    @lint-actions

[doc('Replay CI job selection locally')]
replay-ci:
    @replay-ci

[doc('Replay Pages triggers without deploying')]
replay-pages:
    @replay-pages

[doc('Regenerate configuration schemas')]
generate-schemas:
    @generate-schemas

[doc('Regenerate synthetic test fonts')]
generate-fonts:
    @generate-fonts

[doc('Regenerate offline integration fonts and licenses from upstream')]
generate-integration-fonts:
    @generate-integration-fonts

[doc('Inspect template line endings')]
template-eol:
    @template-eol

[doc('Audit workflows with zizmor')]
audit-actions:
    @audit-actions

[doc('Compare advisory workspace import checks')]
lint-imports:
    @lint-imports

[doc('Run the application with debug logging')]
run-debug *ARGS:
    @run-debug
