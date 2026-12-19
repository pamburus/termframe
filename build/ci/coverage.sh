#!/bin/bash

set -euo pipefail

# Continuous mode (%c) writes the counters to the profile while the program runs, so the
# profile keeps what a process did before a signal ended it. It needs extra build flags.
RUSTFLAGS="-C instrument-coverage"
case "$(uname -s)" in
    Darwin)
        # The runtime maps these sections onto the profile file, so they must start on a page boundary.
        for section in __llvm_prf_cnts __llvm_prf_bits __llvm_prf_data; do
            RUSTFLAGS+=" -C link-arg=-Wl,-sectalign,__DATA,${section},0x4000"
        done
        ;;
    Linux)
        RUSTFLAGS+=" -C llvm-args=-runtime-counter-relocation"
        ;;
esac
export RUSTFLAGS
# llvm-cov reads only the coverage map, so debug info would only take disk space and writes.
export CARGO_PROFILE_DEV_DEBUG=0
export CARGO_TARGET_DIR="target/coverage"
export LLVM_PROFILE_FILE="${PWD:?}/target/coverage/test-%m-%p%c.profraw"
# Keep coverage maps local to this checkout and regenerate them on every rebuild.
# Cached compiler output can name another worktree, and incremental rebuilds can lose
# the executable's coverage mapping (#951).
export RUSTC_WRAPPER=
export RUSTC_WORKSPACE_WRAPPER=
export CARGO_INCREMENTAL=0
# Kache can also intercept cargo directly through a PATH shim.
export KACHE_DISABLED=1
MAIN_EXECUTABLE="target/coverage/debug/termframe"
SCHEMA_EXECUTABLE="target/coverage/debug/generate-schemas"

LLVM_BIN=$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's|host: ||p')/bin

LLVM_PROFILE_PATTERN="target/coverage/test-*.profraw"
PROFDATA_FILE="target/coverage.profdata"
IGNORE=(
    # Standard Rust directories
    '/.cargo/'
    '/.rustup/'
    # Generated code
    '_capnp\.rs$'
    # Test files themselves (we want to measure what they test, not the test code)
    '/tests\.rs$'
    '/tests/'
)

function executables() {
    printf '%s\n' "${MAIN_EXECUTABLE:?}" "${SCHEMA_EXECUTABLE:?}"
    cargo test --workspace --tests --no-run --message-format=json \
    | jq -r 'select(.profile.test == true) | .filenames[]' \
    | grep -v dSYM -
}

cargo build --locked -p generate-schemas
LLVM_COV_OBJECTS=$(executables | xargs -I {} echo -object {})
LLVM_COV_FLAGS=(
    "${IGNORE[@]/#/--ignore-filename-regex=}"
    "--instr-profile=${PROFDATA_FILE:?}"
    ${LLVM_COV_OBJECTS:?}
)

function clean() {
    rm -f \
        ${LLVM_PROFILE_PATTERN:?}
}

function test() {
    cargo test --tests --workspace
    "${SCHEMA_EXECUTABLE:?}" --check
}

function merge() {
    "${LLVM_BIN:?}/llvm-profdata" merge \
        -o ${PROFDATA_FILE:?} \
        -sparse \
        ${LLVM_PROFILE_PATTERN:?}
    # The runtime reports a failed setup only in the output of each test, and the profiles then hold nothing.
    local summary
    summary=$("${LLVM_BIN:?}/llvm-profdata" show ${PROFDATA_FILE:?})
    if grep -qx 'Total functions: 0' <<<"${summary}"; then
        echo "error: the profiles hold no counts" >&2
        exit 1
    fi
}

function report() {
    "${LLVM_BIN:?}/llvm-cov" \
        report \
        --show-region-summary=false \
        --show-branch-summary=false \
        --summary-only \
        "${LLVM_COV_FLAGS[@]}"
}

function publish() (
    staging=$(mktemp target/lcov.info.XXXXXX)
    trap 'rm -f "$staging"' EXIT
    "${LLVM_BIN:?}/llvm-cov" \
        export \
        --format="lcov" \
        "${LLVM_COV_FLAGS[@]}" \
    > "$staging"
    # A compiler wrapper can remap source paths (kunobi-ninja/kache#2290). Tools that match the report
    # with the checkout would then skip those sources and find nothing uncovered, so refuse a report
    # naming sources that aren't on disk. Paths of the prebuilt standard library are virtual.
    local missing
    missing=$(sed -n 's/^SF://p' "$staging" | while IFS= read -r path; do
        case "${path}" in
            (/rustc/*) ;;
            (*) [ -e "${path}" ] || printf '%s\n' "${path}" ;;
        esac
    done)
    if [ -n "${missing}" ]; then
        echo "error: the coverage report names sources that don't exist:" >&2
        head -n 5 <<<"${missing}" >&2
        exit 1
    fi
    mv "$staging" target/lcov.info
)

# Steps that read no input file read an empty one, as in CI, whatever the caller passes.
clean; test </dev/null; merge; report; publish
