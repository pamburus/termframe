#!/bin/bash
# Replay the workflow shell with failures at the external boundaries.
set -euo pipefail
workflow=.github/workflows/release.yml
step() {
    awk -v label="$1" '
        $0 == "      - name: " label { found = 1 }
        found && /^        run: / { body = 1; next }
        body && /^      - / { exit }
        body { sub(/^          /, ""); print }
    ' "$workflow"
}

export RELEASE_TAG=v1.0.0 VERSION=1.0.0 TARGET_BRANCH=main GITHUB_SHA=source
export RUNNER_TEMP=/tmp READ_TOKEN=fake
# Called by the extracted workflow shell.
# shellcheck disable=SC2329
gh() {
    case "$1 $2" in
        "release view")
            if [[ "$scenario" == lookup && ! -e "$marker" ]]; then
                touch "$marker"
                return 1
            fi
            echo '{"isDraft":true,"isPrerelease":true}' ;;
        "release edit") echo published ;;
        *) return 1 ;;
    esac
}
git() {
    if [[ "$1" == rev-parse ]]; then echo tip; fi
    if [[ "$1" == push ]]; then echo pushed; fi
}
uv() {
    if [[ "$scenario" == missing_tag ]]; then
        [[ "$*" != *" --draft "* ]]
    else
        [[ "$scenario" == corrected ]]
    fi
}
export -f gh git uv
marker=$(mktemp -d)/attempt
export marker
trap 'rm -f "$marker" "$marker.out"; rmdir "${marker%/*}"' EXIT

awk '/- name: Validate metadata before creating a public tag/ { validated=1 }
     /- name: Push the release tag/ { if (!validated) exit 1 }' "$workflow"
publish=$(step 'Publish the release and update Latest')
prepare=$(step 'Validate metadata before creating a public tag')
tag=$(step 'Push the release tag')
[[ -n "$prepare" && -n "$tag" && -n "$publish" ]]
for scenario in lookup invalid missing_tag; do
    export scenario
    if output=$(bash -euo pipefail -c "$publish"); then exit 1; fi
    [[ -z "$output" ]]
done
[[ -e "$marker" ]]
scenario=invalid
if output=$(bash -euo pipefail -c "$prepare"$'\n'"$tag"); then exit 1; fi
[[ -z "$output" ]]
scenario=corrected
[[ "$(bash -euo pipefail -c "$prepare"$'\n'"$tag")" == pushed ]]
[[ "$(bash -euo pipefail -c "$publish")" == published ]]

# A stale rerun must never cancel another head. Exercise the selection script
# on a sync, close and publication with two PRs initially sharing a head.
workflow=.github/workflows/release-metadata.yml
grep -Fq "group: metadata-\${{ matrix.sha }}" "$workflow"
grep -q 'types: .*closed' "$workflow"
select_heads=$(sed -n '/^          set -o pipefail/,/^          echo "pulls=/p' "$workflow")
export HEAD_SHA=current BEFORE=previous EVENT=pull_request_target GITHUB_OUTPUT="$marker.out"
export GITHUB_REPOSITORY=pamburus/termframe
gh() { [[ "$scenario" != outage ]] || return 1; echo '[[{"number":1,"head":{"sha":"current"}},{"number":2,"head":{"sha":"previous"}},{"number":3,"head":{"sha":"other"}}]]'; }
export -f gh
scenario=outage
: > "$GITHUB_OUTPUT"
bash -euo pipefail -c "$select_heads"
[[ "$(cat "$GITHUB_OUTPUT")" == 'pulls=["current","previous"]' ]]
BEFORE=''
: > "$GITHUB_OUTPUT"
bash -euo pipefail -c "$select_heads"
[[ "$(cat "$GITHUB_OUTPUT")" == 'pulls=["current"]' ]]
scenario=corrected
EVENT=release
: > "$GITHUB_OUTPUT"
bash -euo pipefail -c "$select_heads"
[[ "$(cat "$GITHUB_OUTPUT")" == *'"other"'* ]]

# A retained matrix can name a closed PR. Resolve the surviving owner
# after entering SHA concurrency, or skip an abandoned head.
resolve=$(sed -n '/^          numbers=..gh api/,/^          echo "numbers=/p' "$workflow")
export EXPECTED_HEAD=previous
scenario=outage
: > "$GITHUB_OUTPUT"
if bash -euo pipefail -c "$resolve"; then exit 1; fi
[[ ! -s "$GITHUB_OUTPUT" ]]
scenario=corrected
: > "$GITHUB_OUTPUT"
bash -euo pipefail -c "$resolve"
[[ "$(cat "$GITHUB_OUTPUT")" == 'numbers=[2]' ]]
EXPECTED_HEAD=gone
: > "$GITHUB_OUTPUT"
bash -euo pipefail -c "$resolve"
[[ "$(cat "$GITHUB_OUTPUT")" == 'numbers=[]' ]]

# All following steps, including both POSTs and the three setup actions,
# must skip an empty owner list. Lookup failures still set a failed status.
awk '
    /- id: owner/ { next }
    /- name: Resolve current owner/ { owner=1; next }
    owner && /^      - / {
        if (getline <= 0 || !/if: .*steps.owner.outputs.numbers != / || !/\[\]..*$/) exit 1
        guarded++
    }
    END { if (guarded != 6) exit 1 }
' "$workflow"
grep -Fq "if: (success() || failure()) && steps.owner.outputs.numbers != '[]'" "$workflow"
