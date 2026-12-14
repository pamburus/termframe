#!/bin/bash
#
# Prints the tag of the previous release: the highest release version (vX.Y.Z, without a pre-release suffix) that is
# merged into HEAD and published on GitHub. Prints nothing when there is none. A tag without a published release, such
# as one left by an interrupted release run, does not count.
#
# Warns, as a GitHub Actions annotation when run there, about a release tag that was cut from HEAD but is not merged
# into it, for example when merging a published release into its branch failed. Such a tag adds nothing to HEAD but
# the release workflow's own commits, which the workflow commits itself as its bot. Release tags of other branches,
# such as newer versions on main seen from a maintenance branch, add commits of their own and are not reported; that
# includes pull requests the bot authors, since GitHub commits their merges.
#
# Needs GITHUB_REPO (owner/name) and a gh login or GH_TOKEN.

set -euo pipefail

# The identity the release workflow commits as, see .github/workflows/release.yml.
release_bot_email='234988995+missionis[bot]@users.noreply.github.com'

release_tags() {
    git tag -l 'v*.*.*' "$@" | { grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' || true; }
}

if ! published=$(
    gh api --paginate "repos/${GITHUB_REPO:?}/releases?per_page=100" |
        jq -rs '
            if length == 0 then error("Missing release list") else . end
            | .[][] | select(.draft == false and .published_at != null) | .tag_name
        '
); then
    echo "Failed to look up published GitHub releases" >&2
    exit 1
fi

is_published() {
    grep -Fqx -- "$1" <<< "$published"
}

previous=
while read -r tag; do
    if is_published "$tag"; then
        previous=$tag
        break
    fi
done < <(release_tags --merged HEAD --sort=-version:refname)

if [[ "${GITHUB_ACTIONS:-}" == true ]]; then
    warning='::warning::'
else
    warning='warning: '
fi
while read -r tag; do
    committers=$(git log --format=%ce "$tag" --not HEAD)
    if grep -Fqvx -- "$release_bot_email" <<< "$committers"; then
        continue
    fi
    if is_published "$tag"; then
        echo "${warning}release $tag is published but not merged into HEAD; merge it so that releases continue from it" >&2
    else
        echo "${warning}release tag $tag is not merged into HEAD and its release is not published; finish its release run or delete the tag" >&2
    fi
done < <(release_tags --no-merged HEAD)

echo "$previous"
