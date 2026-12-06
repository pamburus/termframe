#!/bin/bash

set -euo pipefail

repo=$(git rev-parse --show-toplevel)
fixture=$(mktemp -d)
trap 'rm -rf "$fixture"' EXIT
cd "$fixture"
cp "$repo/cliff.toml" .

git init -q
git config user.name Fixture
git config user.email fixture@example.test
git config commit.gpgsign false
git commit --allow-empty -qm 'feat(core): add initial feature'
git tag v0.10.3-rc.1
git commit --allow-empty -qm 'fix(core): fix before stable release'
git tag v0.10.3
git switch -qc other-release
git commit --allow-empty -qm 'feat(core): add off-branch change'
git tag v1.0.0
git switch -qc maintenance v0.10.3
git commit --allow-empty -qm 'fix(core): fix before draft'
git tag v0.11.0
git commit --allow-empty -qm 'fix(core): fix after draft'
git tag v0.11.1
git commit --allow-empty -qm 'fix(core): fix after orphaned tag'

# Simulate the pages emitted by gh, with the eligible release on page two.
mkdir bin
cat > bin/gh <<'EOF'
#!/bin/bash
[[ "$*" == 'api --paginate repos/example/fixture/releases?per_page=100' ]] || exit 2
cat "$RELEASE_FIXTURE"
exit "${RELEASE_LOOKUP_STATUS:-0}"
EOF
chmod +x bin/gh
export PATH="$fixture/bin:$PATH"
export GITHUB_REPO=example/fixture VERSION=0.12.0 GIT_CLIFF_OFFLINE=true
export RELEASE_FIXTURE="$fixture/releases.json"
cat > "$RELEASE_FIXTURE" <<'EOF'
[{"tag_name":"v1.0.0","draft":false,"published_at":"2026-11-01T00:00:00Z"},{"tag_name":"v0.11.0","draft":true,"published_at":null},{"tag_name":"v0.10.3-rc.1","draft":false,"published_at":"2026-09-01T00:00:00Z"}]
[{"tag_name":"v0.10.3","draft":false,"published_at":"2026-10-01T00:00:00Z"}]
EOF

generate="$repo/build/ci/generate-release-notes.sh"
"$generate"
grep -F 'Fixed before draft' RELEASE_NOTES.md
grep -F 'Fixed after draft' RELEASE_NOTES.md
grep -F 'Fixed after orphaned tag' RELEASE_NOTES.md
grep -F '/compare/v0.10.3...v0.12.0' RELEASE_NOTES.md
if grep -E 'Added initial feature|Fixed before stable release|Added off-branch change' RELEASE_NOTES.md; then
    exit 1
fi

printf '[]\n' > "$RELEASE_FIXTURE"
"$generate"
grep -F 'Added initial feature' RELEASE_NOTES.md
grep -F 'Fixed after orphaned tag' RELEASE_NOTES.md
grep -F '/commits/v0.12.0' RELEASE_NOTES.md

rm RELEASE_NOTES.md
if RELEASE_LOOKUP_STATUS=1 "$generate"; then
    echo 'Expected release lookup to fail' >&2
    exit 1
fi
test ! -e RELEASE_NOTES.md
echo 'Release lookup failure stopped changelog generation'
