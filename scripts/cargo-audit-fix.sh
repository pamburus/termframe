#!/bin/bash

set -euo pipefail

# cargo-audit exits with an error when it finds vulnerabilities, so its status says nothing here.
report=$(cargo audit --json || true)
jq -e '.vulnerabilities.list | type == "array"' >/dev/null <<<"${report}"

jq -r '.vulnerabilities.list[].package | "\(.name)@\(.version)"' <<<"${report}" | sort -u | while read -r package; do
    cargo update --package "${package:?}"
done
