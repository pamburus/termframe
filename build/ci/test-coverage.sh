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
if [[ "$*" == *--no-run* ]]; then
    echo '{"profile":{"test":true},"filenames":["target/coverage/debug/deps/fixture-test"]}'
else
    printf '%s\n' "RUSTFLAGS=$RUSTFLAGS" "LLVM_PROFILE_FILE=$LLVM_PROFILE_FILE" \
        "KACHE_SEED_INCREMENTAL=${KACHE_SEED_INCREMENTAL-}" \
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
echo "llvm-cov $1"
EOF
chmod +x bin/* sysroot/lib/rustlib/fixture-host/bin/*
export PATH="$fixture/bin:$PATH"

coverage="$repo/build/ci/coverage.sh"

PROFILE_SUMMARY=3 "$coverage"
test -e target/lcov.info
grep -Fx "LLVM_PROFILE_FILE=$fixture/target/coverage/test-%m-%p%c.profraw" test-env.txt
grep -Fx "KACHE_SEED_INCREMENTAL=0" test-env.txt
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
