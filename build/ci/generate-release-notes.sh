#!/bin/bash

set -euo pipefail

release_tag="v${VERSION:?}"
previous_tag=$("$(dirname "$0")/previous-release.sh")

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
