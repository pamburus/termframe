#!/bin/bash

set -euo pipefail

release_tag="v${VERSION:?}"
merged_tags=$(git tag -l "v*.*.*" --merged HEAD)
if ! previous_tag=$(
    gh api --paginate "repos/${GITHUB_REPO:?}/releases?per_page=100" |
        jq -rse --arg merged "$merged_tags" '
            if length == 0 then error("Missing release list") else . end
            | ($merged | split("\n")) as $tags
            | [.[][] | select(.draft == false and .published_at != null and (.tag_name | IN($tags[])))]
            | max_by(.published_at) | .tag_name // ""
        '
); then
    echo "Failed to look up published GitHub releases" >&2
    exit 1
fi

set --
tag_pattern='^$'
if [[ -n "$previous_tag" ]]; then
    echo "Generating release notes since $previous_tag"
    set -- "$previous_tag..HEAD"
    # Unpublished tags must not split the selected range into separate releases.
    escaped_tag=$(printf '%s\n' "$previous_tag" | sed 's/[][\.^$*+?(){}|]/\\&/g')
    tag_pattern="^$escaped_tag\$"
else
    echo "No published release in HEAD history. Generating notes from the beginning."
fi

git-cliff --tag-pattern "$tag_pattern" --tag "$release_tag" --output RELEASE_NOTES.md --verbose "$@"
# The footer is the last part of the template, so it proves the whole template rendered.
grep -q 'Full Changelog' RELEASE_NOTES.md
