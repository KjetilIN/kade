#!/usr/bin/env bash
# Bumps the crate version in Cargo.toml and Cargo.lock and moves the
# changelog's [Unreleased] section under the new version.
#
#   scripts/bump-version.sh 0.2.0
#
# The new version must be valid semver (X.Y.Z or X.Y.Z-pre) and strictly
# greater than the current one. Sourcing this file with BUMP_VERSION_LIB=1
# only defines the helpers (used by scripts/test-bump-version.sh).
set -euo pipefail

semver_re='^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z.-]+)?$'

is_semver() {
    [[ "$1" =~ $semver_re ]]
}

# version_gt A B: succeeds if A > B. Both must be valid semver. A prerelease
# sorts below its release (1.0.0-rc.1 < 1.0.0); two prereleases of the same
# version compare by `sort -V`.
version_gt() {
    local a="$1" b="$2" i
    [[ "$a" =~ $semver_re ]] || return 1
    local a_parts=("${BASH_REMATCH[1]}" "${BASH_REMATCH[2]}" "${BASH_REMATCH[3]}") a_pre="${BASH_REMATCH[4]#-}"
    [[ "$b" =~ $semver_re ]] || return 1
    local b_parts=("${BASH_REMATCH[1]}" "${BASH_REMATCH[2]}" "${BASH_REMATCH[3]}") b_pre="${BASH_REMATCH[4]#-}"

    for i in 0 1 2; do
        if ((a_parts[i] > b_parts[i])); then return 0; fi
        if ((a_parts[i] < b_parts[i])); then return 1; fi
    done
    if [ -z "$a_pre" ] && [ -n "$b_pre" ]; then return 0; fi
    if [ -n "$a_pre" ] && [ -z "$b_pre" ]; then return 1; fi
    if [ "$a_pre" = "$b_pre" ]; then return 1; fi
    [ "$(printf '%s\n%s\n' "$a_pre" "$b_pre" | sort -V | tail -n1)" = "$a_pre" ]
}

current_version() {
    awk -F'"' '/^\[package\]/ { in_pkg = 1; next } /^\[/ { in_pkg = 0 } in_pkg && /^version = / { print $2; exit }' Cargo.toml
}

main() {
    cd "$(dirname "${BASH_SOURCE[0]}")/.."
    local new="${1:-}" current
    if [ -z "$new" ]; then
        echo "usage: scripts/bump-version.sh X.Y.Z" >&2
        exit 2
    fi
    new="${new#v}"
    current="$(current_version)"

    if ! is_semver "$new"; then
        echo "error: '$new' is not a valid semver version (expected X.Y.Z or X.Y.Z-pre)" >&2
        exit 1
    fi
    if ! version_gt "$new" "$current"; then
        echo "error: $new is not greater than the current version $current" >&2
        exit 1
    fi

    local tmp
    tmp="$(mktemp)"
    awk -v ver="$new" '
        /^\[package\]/ { in_pkg = 1 }
        /^\[/ && !/^\[package\]/ { in_pkg = 0 }
        in_pkg && !done && /^version = / { print "version = \"" ver "\""; done = 1; next }
        { print }
    ' Cargo.toml > "$tmp"
    mv "$tmp" Cargo.toml

    # Rewrites only this crate's entry in Cargo.lock.
    cargo update --workspace --quiet

    scripts/changelog.sh --release "$new"
    echo "Bumped $current -> $new"
}

if [ "${BUMP_VERSION_LIB:-}" != 1 ]; then
    main "$@"
fi
