#!/bin/bash

set -euo pipefail

repo=$(git rev-parse --show-toplevel)
fixture=$(mktemp -d)
trap 'rm -rf "$fixture"' EXIT
cd "$fixture"
mkdir -p bin sysroot/lib/rustlib/fixture-host/bin target/coverage

# Simulate the toolchain: cargo records the environment of the test run, and llvm-profdata
# reports the summary given in PROFILE_SUMMARY, or fails when PROFILE_SHOW_STATUS is set.
cat > bin/rustc <<EOF
#!/bin/bash
case "\$*" in
    '--print sysroot') echo '$fixture/sysroot' ;;
    -vV) echo 'host: fixture-host' ;;
    *) exit 2 ;;
esac
EOF
cat > bin/cargo <<'EOF'
#!/bin/bash
if [[ "$*" == 'build --locked -p generate-schemas' ]]; then
    if [[ "${SCHEMA_BUILD_STATUS:-0}" != 0 ]]; then
        exit "$SCHEMA_BUILD_STATUS"
    fi
    mkdir -p target/coverage/debug
    cat > target/coverage/debug/generate-schemas <<'SCHEMA_TOOL'
#!/bin/bash
set -eu
test "$*" = --check
printf '%s\n' "$*" > schema-check.txt
exit "${SCHEMA_CHECK_STATUS:-0}"
SCHEMA_TOOL
    chmod +x target/coverage/debug/generate-schemas
elif [[ "$*" == *--no-run* ]]; then
    echo '{"profile":{"test":true},"filenames":["target/coverage/debug/deps/fixture-test"]}'
else
    printf '%s\n' "RUSTFLAGS=$RUSTFLAGS" "LLVM_PROFILE_FILE=$LLVM_PROFILE_FILE" \
        "RUSTC_WRAPPER=${RUSTC_WRAPPER-unset}" \
        "RUSTC_WORKSPACE_WRAPPER=${RUSTC_WORKSPACE_WRAPPER-unset}" \
        "CARGO_INCREMENTAL=${CARGO_INCREMENTAL-}" "KACHE_DISABLED=${KACHE_DISABLED-}" \
        "CARGO_PROFILE_DEV_DEBUG=${CARGO_PROFILE_DEV_DEBUG-}" > test-env.txt
fi
EOF
cat > sysroot/lib/rustlib/fixture-host/bin/llvm-profdata <<'EOF'
#!/bin/bash
case "$1" in
    merge) while [ "$1" != -o ]; do shift; done; touch "$2" ;;
    show) printf 'Total functions: %s\nTotal count: 0\n' "$PROFILE_SUMMARY"; exit "${PROFILE_SHOW_STATUS:-0}" ;;
    *) exit 2 ;;
esac
EOF
cat > sysroot/lib/rustlib/fixture-host/bin/llvm-cov <<'EOF'
#!/bin/bash
if [[ "$1" == export ]]; then
    printf '%s\n' "$@" > export-args.txt
fi
echo "llvm-cov $1"
# LCOV_SOURCES holds one source path per line.
if [ "$1" = export ] && [ -n "${LCOV_SOURCES:-}" ]; then
    sed 's/^/SF:/' <<<"$LCOV_SOURCES"
fi
if [ "$1" = export ]; then
    exit "${EXPORT_STATUS:-0}"
fi
EOF
chmod +x bin/* sysroot/lib/rustlib/fixture-host/bin/*
export PATH="$fixture/bin:$PATH"

coverage="$repo/build/ci/coverage.sh"

RUSTC_WRAPPER=fixture-wrapper RUSTC_WORKSPACE_WRAPPER=fixture-workspace-wrapper \
    CARGO_INCREMENTAL=1 KACHE_DISABLED=0 PROFILE_SUMMARY=3 "$coverage"
test -e target/lcov.info
grep -Fx -- --check schema-check.txt
awk '$0 == "-object" { getline; if ($0 == "target/coverage/debug/generate-schemas") found = 1 } END { exit !found }' export-args.txt
grep -Fx "LLVM_PROFILE_FILE=$fixture/target/coverage/test-%m-%p%c.profraw" test-env.txt
grep -Fx "RUSTC_WRAPPER=" test-env.txt
grep -Fx "RUSTC_WORKSPACE_WRAPPER=" test-env.txt
grep -Fx "CARGO_INCREMENTAL=0" test-env.txt
grep -Fx "KACHE_DISABLED=1" test-env.txt
grep -Fx "CARGO_PROFILE_DEV_DEBUG=0" test-env.txt
case "$(uname -s)" in
    Darwin)
        for section in __llvm_prf_cnts __llvm_prf_bits __llvm_prf_data; do
            grep -F -- "-C link-arg=-Wl,-sectalign,__DATA,${section},0x4000" test-env.txt
        done
        ;;
    Linux)
        grep -F -- '-C llvm-args=-runtime-counter-relocation' test-env.txt
        ;;
esac

rm target/lcov.info
if PROFILE_SUMMARY=0 "$coverage"; then
    echo 'Expected profiles without counts to fail' >&2
    exit 1
fi
test ! -e target/lcov.info

if PROFILE_SUMMARY=3 PROFILE_SHOW_STATUS=1 "$coverage"; then
    echo 'Expected a failed profile summary to fail' >&2
    exit 1
fi
test ! -e target/lcov.info
echo 'Coverage stopped on profiles without counts'

rm schema-check.txt
if PROFILE_SUMMARY=3 SCHEMA_BUILD_STATUS=42 "$coverage"; then
    echo 'Expected a failed schema build to stop coverage' >&2
    exit 1
fi
test ! -e schema-check.txt
test ! -e target/lcov.info

if PROFILE_SUMMARY=3 SCHEMA_CHECK_STATUS=1 "$coverage"; then
    echo 'Expected a failed schema check to stop coverage' >&2
    exit 1
fi
grep -Fx -- --check schema-check.txt
test ! -e target/lcov.info
echo 'Coverage stopped on schema build and check failures'

# Sources outside the checkout, such as dependencies in a custom CARGO_HOME, count when they exist.
dependency=$(mktemp -d)
trap 'rm -rf "$fixture" "$dependency"' EXIT
mkdir src "$dependency/src"
touch src/main.rs src/lib.rs "$dependency/src/lib.rs"
sources=("$fixture/src/main.rs" "$(pwd -P)/src/lib.rs" "$dependency/src/lib.rs" /rustc/0000/library/std/src/lib.rs)
LCOV_SOURCES=$(printf '%s\n' "${sources[@]}") PROFILE_SUMMARY=3 "$coverage"
for source in "${sources[@]}"; do
    grep -Fx "SF:$source" target/lcov.info
done

cp target/lcov.info previous-lcov.info
if LCOV_SOURCES="$fixture/src/main.rs" PROFILE_SUMMARY=3 EXPORT_STATUS=1 "$coverage"; then
    echo 'Expected a failed export to stop coverage' >&2
    exit 1
fi
cmp previous-lcov.info target/lcov.info
test -z "$(find target -maxdepth 1 -name 'lcov.info.*' -print)"
echo 'Coverage preserved the previous report after an export failure'

rm target/lcov.info
if LCOV_SOURCES=$(printf '%s\n' "$fixture/src/main.rs" /src/src/lib.rs) PROFILE_SUMMARY=3 "$coverage" 2> stderr.txt; then
    echo 'Expected a report with sources that do not exist to fail' >&2
    exit 1
fi
grep -Fx /src/src/lib.rs stderr.txt
test ! -e target/lcov.info
test -z "$(find target -maxdepth 1 -name 'lcov.info.*' -print)"
echo 'Coverage stopped on a report with sources that do not exist'
