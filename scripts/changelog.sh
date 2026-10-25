#!/usr/bin/env bash
# Regenerates the `## [Unreleased]` section of CHANGELOG.md from the commits
# since the latest v* tag, using git-cliff and cliff.toml.
#
#   scripts/changelog.sh                  # refresh [Unreleased]
#   scripts/changelog.sh --release 0.2.0  # turn it into `## [0.2.0] - <today>`
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

repo_url="https://github.com/KjetilIN/kade"
release=""
if [ "${1:-}" = "--release" ]; then
    release="${2:?usage: scripts/changelog.sh [--release X.Y.Z]}"
elif [ -n "${1:-}" ]; then
    echo "usage: scripts/changelog.sh [--release X.Y.Z]" >&2
    exit 2
fi

prev_tag="$(git describe --tags --abbrev=0 --match 'v[0-9]*' 2>/dev/null || true)"
if [ -z "$prev_tag" ]; then
    echo "No v* tag found. Tag the last release (e.g. v0.1.0) before generating the changelog." >&2
    exit 1
fi

# sed drops the blank lines git-cliff leaves above the first heading.
body="$(git-cliff --config cliff.toml --unreleased --strip all 2>/dev/null | sed '/./,$!d')"

heading=""
if [ -n "$release" ]; then
    heading="## [$release] - $(date -u +%Y-%m-%d)"
fi

tmp="$(mktemp)"
BODY="$body" HEADING="$heading" awk '
    # Copy everything up to [Unreleased], write the new section, skip the old
    # Unreleased body up to the next version heading, then copy the rest.
    !done && /^## \[Unreleased\]/ {
        print
        print ""
        if (ENVIRON["HEADING"] != "") { print ENVIRON["HEADING"]; print "" }
        if (ENVIRON["BODY"] != "") { print ENVIRON["BODY"]; print "" }
        skipping = 1; done = 1; next
    }
    skipping && /^## \[/ { skipping = 0 }
    !skipping { print }
' CHANGELOG.md > "$tmp"

if [ -n "$release" ]; then
    # Point [Unreleased] at the new tag and add a compare link for the release.
    awk -v url="$repo_url" -v prev="$prev_tag" -v ver="$release" '
        /^\[Unreleased\]: / {
            print "[Unreleased]: " url "/compare/v" ver "...HEAD"
            print "[" ver "]: " url "/compare/" prev "...v" ver
            next
        }
        { print }
    ' "$tmp" > "$tmp.links"
    mv "$tmp.links" "$tmp"
fi

mv "$tmp" CHANGELOG.md
