#!/bin/bash

set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../.."
repo=$PWD
workspaces=(. tools/tasks)
raw_log=$(mktemp)
update_log=$(mktemp)
trap 'unlink "$raw_log"; unlink "$update_log"' EXIT
for workspace in "${workspaces[@]}"; do
  echo "::group::Update $workspace" >&2
  status=0
  (cd "$workspace" && "$repo/scripts/cargo-audit-fix.sh") > "$raw_log" 2>&1 || status=$?
  cat "$raw_log" >&2
  echo "::endgroup::" >&2
  if [[ "$status" != 0 ]]; then
    exit "$status"
  fi
  "$repo/scripts/cargo-update-filter.sh" < "$raw_log"
done > "$update_log"
echo "log=$(jq -Rs . < "$update_log")" >> "$GITHUB_OUTPUT"
echo "table=$(./scripts/cargo-update-to-table.sh < "$update_log" | jq -Rs .)" >> "$GITHUB_OUTPUT"
resolved=true
for workspace in "${workspaces[@]}"; do
  echo "::group::Audit $workspace"
  if ! (cd "$workspace" && cargo audit); then
    resolved=false
  fi
  echo "::endgroup::"
done
echo "resolved=$resolved" >> "$GITHUB_OUTPUT"
