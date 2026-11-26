#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fixture="$(mktemp -d)"
trap 'rm -rf "$fixture"' EXIT
mkdir -p "$fixture/scripts" "$fixture/bin"
cp "$root/scripts/changelog.sh" "$fixture/scripts/"

cat > "$fixture/bin/git-cliff" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
[ "$*" = "--config cliff.toml --unreleased --strip all" ]
printf '\n\n### Added\n- Fresh change\n'
EOF
chmod +x "$fixture/bin/git-cliff"
export PATH="$fixture/bin:$PATH"

cd "$fixture"
git init -q
git -c user.name=Test -c user.email=test@example.com \
    -c commit.gpgsign=false -c core.hooksPath=/dev/null \
    commit --quiet --allow-empty -m initial

cat > CHANGELOG.md <<'EOF'
# Changelog

## [Unreleased]

### Old
- Stale change

## [0.1.0] - 2026-01-01

### Added
- Previous release

[Unreleased]: https://github.com/KjetilIN/kade/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/KjetilIN/kade/releases/tag/v0.1.0
EOF
cp CHANGELOG.md original

if bash scripts/changelog.sh > output 2>&1; then
    echo "Expected changelog generation without a release tag to fail" >&2
    exit 1
fi
grep -q 'No v\* tag found' output
cmp original CHANGELOG.md

git -c tag.gpgSign=false tag v0.1.0
bash scripts/changelog.sh
cat > expected <<'EOF'
# Changelog

## [Unreleased]

### Added
- Fresh change

## [0.1.0] - 2026-01-01

### Added
- Previous release

[Unreleased]: https://github.com/KjetilIN/kade/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/KjetilIN/kade/releases/tag/v0.1.0
EOF
diff -u expected CHANGELOG.md
bash scripts/changelog.sh
diff -u expected CHANGELOG.md

bash scripts/changelog.sh --release 0.2.0
sed -E 's/^(## \[0\.2\.0\] - )[0-9]{4}-[0-9]{2}-[0-9]{2}$/\1DATE/' CHANGELOG.md > actual
cat > expected <<'EOF'
# Changelog

## [Unreleased]

## [0.2.0] - DATE

### Added
- Fresh change

## [0.1.0] - 2026-01-01

### Added
- Previous release

[Unreleased]: https://github.com/KjetilIN/kade/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/KjetilIN/kade/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/KjetilIN/kade/releases/tag/v0.1.0
EOF
diff -u expected actual
echo "All changelog tests passed"
