#!/bin/bash

set -euo pipefail

repo=$(git rev-parse --show-toplevel)
script="$repo/build/ci/previous-release.sh"
fixture=$(mktemp -d)
trap 'rm -rf "$fixture"' EXIT
cd "$fixture"

failures=0
fail() {
    echo "FAIL: $*" >&2
    exit 1
}

# Records a failed expectation and goes on, so that one run reports every case that fails.
mismatch() {
    echo "FAIL: $*" >&2
    failures=$((failures + 1))
}

# Runs the script and checks its output, and that it warns exactly once for each of the given texts.
expect() {
    local want=$1 got text
    shift
    got=$("$script" 2> stderr) || fail "script failed: $(cat stderr)"
    [[ "$got" == "$want" ]] || mismatch "expected '$want', got '$got' on $(git branch --show-current)"
    for text in "$@"; do
        grep -F -- "$text" stderr > /dev/null || mismatch "expected a warning with '$text' on $(git branch --show-current), got: $(cat stderr)"
    done
    (($(wc -l < stderr) == $#)) || mismatch "expected $# warnings on $(git branch --show-current), got: $(cat stderr)"
}

# The identity the release workflow commits as, which the script recognizes its commits by.
bot_email=$(sed -n 's/^ *git config --local user.email "\(.*\)"$/\1/p' "$repo/.github/workflows/release.yml" | sort -u)
[[ -n "$bot_email" && "$bot_email" != *$'\n'* ]] || fail "expected one commit identity in the release workflow, got '$bot_email'"

git init -q -b main
git config user.name Fixture
git config user.email fixture@example.test
git config commit.gpgsign false
git config tag.gpgsign false

commit() { git commit --allow-empty -qm "$1"; }
# Cuts a release from the current branch the way the release workflow does, leaving the branch where it was.
cut_release() {
    git switch -qc "release-prep-$1"
    git -c user.name='missionis[bot]' -c user.email="$bot_email" commit --allow-empty -qm "chore(release): bump version to $1"
    git tag "v$1"
    git switch -q -
}

commit 'feat: initial'
git tag v0.1.0
commit 'feat: second'
git tag v0.2.0
git switch -qc maintenance v0.1.0
commit 'fix: maintenance'
git tag v0.1.1
# The maintenance branch moves on past its release before main merges it.
commit 'fix: after maintenance release'
git switch -q main
git merge -q --no-edit maintenance
commit 'feat: third'
git tag v0.3.0-alpha.1
commit 'feat: fourth'
# Left by an interrupted release run: the tag exists, its release is still a draft.
git tag v0.3.0
commit 'feat: fifth'
# A maintenance branch cut from main after a release tag, and released.
git switch -qc maintenance-0.3
commit 'fix: on maintenance-0.3'
git tag v0.2.1
git switch -q main

# Simulate the pages emitted by gh. v0.1.1 is published after v0.2.0 but has a lower version.
mkdir bin
cat > bin/gh << 'EOF'
#!/bin/bash
[[ "$*" == 'api --paginate repos/example/fixture/releases?per_page=100' ]] || exit 2
cat "$RELEASE_FIXTURE"
exit "${RELEASE_LOOKUP_STATUS:-0}"
EOF
chmod +x bin/gh
export PATH="$fixture/bin:$PATH" GITHUB_REPO=example/fixture RELEASE_FIXTURE="$fixture/releases.json"
cat > "$RELEASE_FIXTURE" << 'EOF'
[{"tag_name":"v0.3.0","draft":true,"published_at":null},{"tag_name":"v0.3.0-alpha.1","draft":false,"published_at":"2026-05-01T00:00:00Z"},{"tag_name":"v0.3.1","draft":false,"published_at":"2026-06-01T00:00:00Z"},{"tag_name":"v0.4.0","draft":false,"published_at":"2026-07-01T00:00:00Z"}]
[{"tag_name":"v0.1.1","draft":false,"published_at":"2026-03-01T00:00:00Z"},{"tag_name":"v0.2.0","draft":false,"published_at":"2026-02-01T00:00:00Z"},{"tag_name":"v0.1.0","draft":false,"published_at":"2026-01-01T00:00:00Z"},{"tag_name":"v0.2.1","draft":false,"published_at":"2026-04-01T00:00:00Z"}]
EOF

# The highest published release, ignoring pre-releases, unpublished tags and publication order. Releases of branches
# that add commits of their own are not reported.
expect v0.2.0
git switch -q maintenance
expect v0.1.1
git switch -q maintenance-0.3
expect v0.2.1

# A release of another line whose own commits are a pull request the bot authored, which GitHub merged, and the
# release commit.
git switch -qc line-0.4 main
GIT_COMMITTER_NAME=GitHub GIT_COMMITTER_EMAIL=noreply@github.com \
    git -c user.name='missionis[bot]' -c user.email="$bot_email" commit --allow-empty -qm 'feat(themes): update all themes'
cut_release 0.4.0
git merge -q --ff-only release-prep-0.4.0
git switch -q main
expect v0.2.0

# A published release that failed to merge back into its branch, and a tag left by a release run that never published.
git switch -q main
cut_release 0.3.1
cut_release 0.3.2
commit 'feat: sixth'
expect v0.2.0 'release v0.3.1 is published but not merged into HEAD' 'release tag v0.3.2 is not merged into HEAD and its release is not published'
git switch -q maintenance
expect v0.1.1

printf '[]\n' > "$RELEASE_FIXTURE"
git switch -q main
expect '' 'release tag v0.3.1 is not merged' 'release tag v0.3.2 is not merged'

grep -Fx "release_bot_email='$bot_email'" "$script" > /dev/null || fail "the script does not recognize $bot_email"

if RELEASE_LOOKUP_STATUS=1 "$script" 2> /dev/null; then
    fail 'expected the release lookup failure to fail the script'
fi

((failures == 0)) || exit 1
echo 'previous-release.sh: all checks passed'
