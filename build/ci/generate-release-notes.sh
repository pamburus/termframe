#!/bin/bash

set -euo pipefail

release_tag="v${VERSION:?}"
previous_tag=${1:-auto}
render() {
    python3 "$(dirname "$0")/release-notes.py" "$previous_tag" "$release_tag"
}

if (( $# )); then
    render
else
    output=$(mktemp RELEASE_NOTES.md.XXXXXX)
    trap 'rm -f "$output"' EXIT
    render > "$output"
    grep -q '^\*\*Full Changelog\*\*:' "$output"
    python3 -c 'import os, sys; os.replace(sys.argv[1], "RELEASE_NOTES.md")' "$output"
fi
