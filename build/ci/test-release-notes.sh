#!/bin/bash

set -euo pipefail

repo=$(git rev-parse --show-toplevel)
fixture=$(mktemp -d)
trap 'rm -rf "$fixture"' EXIT
while read -r name; do unset "$name"; done < <(git rev-parse --local-env-vars)
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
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
[[ "$*" == 'api --paginate --slurp repos/example/fixture/releases?per_page=100' ]] || exit 2
if [[ ${ADVANCE_HEAD:-} == yes ]]; then
    git commit --allow-empty -qm 'docs: next release (#99)' || exit 1
fi
jq -s . "$RELEASE_FIXTURE"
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
grep -F 'Fix before draft' RELEASE_NOTES.md
grep -F 'Fix after draft' RELEASE_NOTES.md
grep -F 'Fix after orphaned tag' RELEASE_NOTES.md
grep -F '/compare/v0.10.3...v0.12.0' RELEASE_NOTES.md
if grep -E 'Add initial feature|Fix before stable release|Add off-branch change' RELEASE_NOTES.md; then
    exit 1
fi

git commit --allow-empty -qm 'feat: add preview (#10)'
git tag preview
git commit --allow-empty -qm 'fix: preview crash (#11)' -m 'Regressed-by: #10'
"$generate"
cp RELEASE_NOTES.md saved
"$generate" auto > automatic
cmp saved automatic
for version in v0.12.0-alpha.1 v0.11.9; do
    uv run --script "$repo/build/ci/release-notes.py" --preview auto "$version" > local
    if [[ $version == v0.12.0-alpha.1 ]]; then cmp saved local; else grep -F '...v0.11.10' local; fi
done
tip=$(git rev-parse HEAD)
ADVANCE_HEAD=yes "$generate" auto > snapshot
test "$(git rev-parse HEAD^)" = "$tip"
cmp saved snapshot
git switch -q --detach "$tip"
grep -Fx -- '- Add preview in #10, #11' automatic
if grep -Fi 'preview crash' automatic; then exit 1; fi
"$generate" preview > explicit
grep -Fx -- '- Preview crash in #11' explicit
cmp saved RELEASE_NOTES.md
validate="$repo/build/ci/release-notes.py"
uv run --script "$validate" --validate preview..HEAD
git commit --allow-empty -qm 'fix: historical (#12)' -m 'Regressed-by: 10'
git commit --allow-empty -qm 'docs: café → SVG (#13)' -m 'Unicode “body”'
LC_ALL=C PYTHONUTF8=0 PYTHONCOERCECLOCALE=0 PYTHONIOENCODING=cp1252 "$generate" preview > encoded
grep -Fx -- '- Café → SVG in #13' encoded
LC_ALL=C PYTHONUTF8=0 PYTHONCOERCECLOCALE=0 uv run --script "$validate" --validate HEAD~1..HEAD
if uv run --script "$validate" --validate preview..HEAD; then exit 1; fi
"$generate" 2> warnings
grep -Fx "$(git rev-parse HEAD~1): invalid trailer 'Regressed-by: 10'" warnings
grep -Fx -- '- Historical in #12' RELEASE_NOTES.md
cp RELEASE_NOTES.md saved
printf '#!/bin/bash\nexit 1\n' > bin/git-cliff
chmod +x bin/git-cliff
if "$generate"; then exit 1; fi
cmp saved RELEASE_NOTES.md
rm bin/git-cliff

"$generate" v0.10.3..v0.11.0 > historical
grep -F 'Fix before draft' historical
grep -F '/compare/v0.10.3...v0.11.0' historical
if grep -E 'Fix before stable release|Fix after draft|Historical' historical; then exit 1; fi
for invalid in v0.10.3.. ..v0.11.0 v0.10.3...v0.11.0 v0.10.3..missing; do
    if "$generate" "$invalid"; then exit 1; fi
done
"$generate" HEAD > empty
test "$(cat empty)" = '**Full Changelog**: https://github.com/example/fixture/compare/HEAD...v0.12.0'

# A failed second pass must leave the previously staged notes intact.
export REAL_CLIFF
REAL_CLIFF=$(command -v git-cliff)
cat > bin/git-cliff <<'EOF'
#!/bin/bash
if [[ $1 == --context ]]; then exec "$REAL_CLIFF" "$@"; fi
touch rendering
exit 1
EOF
chmod +x bin/git-cliff
if "$generate"; then exit 1; fi
test -f rendering
cmp saved RELEASE_NOTES.md
rm bin/git-cliff
rm RELEASE_NOTES.md
mkdir RELEASE_NOTES.md
if "$generate"; then exit 1; fi
rmdir RELEASE_NOTES.md
if compgen -G 'RELEASE_NOTES.md.*'; then exit 1; fi

printf '[]\n' > "$RELEASE_FIXTURE"
"$generate"
grep -F 'Add initial feature' RELEASE_NOTES.md
grep -F 'Fix after orphaned tag' RELEASE_NOTES.md
grep -F '/commits/v0.12.0' RELEASE_NOTES.md

rm RELEASE_NOTES.md
if RELEASE_LOOKUP_STATUS=1 "$generate"; then
    echo 'Expected release lookup to fail' >&2
    exit 1
fi
test ! -e RELEASE_NOTES.md
echo 'Release lookup failure stopped changelog generation'

uv run --script "$repo/build/ci/test-release-regressions.py"
