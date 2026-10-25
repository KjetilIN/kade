#!/usr/bin/env bash
# Table tests for the semver helpers in scripts/bump-version.sh.
set -euo pipefail
BUMP_VERSION_LIB=1 source "$(dirname "${BASH_SOURCE[0]}")/bump-version.sh"

failures=0
check() {
    local expected="$1" desc="$2"; shift 2
    if "$@"; then actual=pass; else actual=fail; fi
    if [ "$actual" != "$expected" ]; then
        echo "FAIL: $desc (expected $expected, got $actual)"
        failures=$((failures + 1))
    fi
}

# is_semver
for v in 0.1.0 1.2.3 10.20.30 1.0.0-rc.1 1.0.0-alpha 0.2.0-beta.2; do
    check pass "is_semver $v" is_semver "$v"
done
for v in "" 1 1.2 1.2.3.4 v1.2.3 01.2.3 1.02.3 1.2.3- 1.2.3+build a.b.c " 1.2.3"; do
    check fail "is_semver '$v'" is_semver "$v"
done

# version_gt NEW CURRENT
check pass "patch bump" version_gt 0.1.1 0.1.0
check pass "minor bump" version_gt 0.2.0 0.1.9
check pass "major bump" version_gt 1.0.0 0.99.99
check pass "numeric, not lexical" version_gt 0.10.0 0.9.0
check pass "release above its prerelease" version_gt 1.0.0 1.0.0-rc.1
check pass "prerelease of a higher version" version_gt 0.2.0-rc.1 0.1.0
check pass "later prerelease" version_gt 1.0.0-rc.2 1.0.0-rc.1
check fail "equal" version_gt 0.1.0 0.1.0
check fail "lower patch" version_gt 0.1.0 0.1.1
check fail "lower minor" version_gt 0.1.9 0.2.0
check fail "prerelease below its release" version_gt 1.0.0-rc.1 1.0.0
check fail "invalid new version" version_gt 1.2 0.1.0

if [ "$failures" -gt 0 ]; then
    echo "$failures test(s) failed"
    exit 1
fi
echo "All bump-version tests passed"
