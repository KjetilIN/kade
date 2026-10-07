#!/usr/bin/env bash
# Prints the space-separated screen ids affected by the files changed between
# <base-ref> and HEAD, per test/screenshots/screens.json. Prints nothing when
# the PR touches no mapped path (=> skip screenshots).
# Usage: scripts/ui-screens.sh <base-ref>
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
map=test/screenshots/screens.json
changed=$(git diff --name-only "$1"...HEAD | jq -R . | jq -s .)

if jq -e --argjson c "$changed" \
    '.shared as $s | $c | any(. as $f | $s | index([$f]))' "$map" >/dev/null; then
    jq -r '.screens | keys | join(" ")' "$map"
    exit 0
fi
jq -r --argjson c "$changed" \
    '.paths as $p | [$c[] | $p[.] // empty] | flatten | unique | join(" ")' "$map"
