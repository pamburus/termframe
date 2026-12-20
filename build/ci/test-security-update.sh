#!/bin/bash

set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../.."
fixture=$(mktemp -d)
trap 'rm -rf "$fixture"' EXIT
mkdir -p "$fixture/bin" "$fixture/build/ci" "$fixture/scripts" "$fixture/tools/tasks"
cp build/ci/security-update.sh "$fixture/build/ci"
cp scripts/cargo-audit-fix.sh scripts/cargo-update-filter.sh scripts/cargo-update-to-table.sh "$fixture/scripts"

cat > "$fixture/bin/cargo" <<'EOF'
#!/bin/bash
set -eu
workspace=${PWD##*/}
printf '%s %s\n' "$workspace" "$*" >> "$AUDIT_LOG"
case "$*" in
  'audit --json')
    if [[ "$workspace" == tasks ]]; then
        if [[ "${MALFORMED:-}" == yes ]]; then exit 1; fi
        echo '{"vulnerabilities":{"list":[{"package":{"name":"fixture","version":"1.0.0"}}]}}'
        exit 1
    fi
    echo '{"vulnerabilities":{"list":[]}}'
    ;;
  'update --package fixture@1.0.0')
    [[ "$workspace" == tasks ]]
    echo '    Updating fixture v1.0.0 -> v1.0.1' >&2
    ;;
  audit)
    if [[ "$workspace" == tasks && "${UNRESOLVED:-}" == yes ]]; then exit 1; fi
    ;;
  *) exit 2 ;;
esac
EOF
chmod +x "$fixture/bin/cargo"
export PATH="$fixture/bin:$PATH" AUDIT_LOG="$fixture/calls" GITHUB_OUTPUT="$fixture/output"
cd "$fixture"

bash build/ci/security-update.sh
grep -Fx 'resolved=true' "$GITHUB_OUTPUT"
grep -Fx "${fixture##*/} audit --json" "$AUDIT_LOG"
grep -Fx 'tasks audit --json' "$AUDIT_LOG"
grep -Fx 'tasks update --package fixture@1.0.0' "$AUDIT_LOG"
grep -Fx "${fixture##*/} audit" "$AUDIT_LOG"
grep -Fx 'tasks audit' "$AUDIT_LOG"

: > "$GITHUB_OUTPUT"
UNRESOLVED=yes bash build/ci/security-update.sh
grep -Fx 'resolved=false' "$GITHUB_OUTPUT"

: > "$GITHUB_OUTPUT"
if MALFORMED=yes bash build/ci/security-update.sh; then
    echo 'Expected a missing task audit report to fail' >&2
    exit 1
fi
test ! -s "$GITHUB_OUTPUT"
