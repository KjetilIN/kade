#!/usr/bin/env bash
# Builds the base and head checkouts, screenshots each affected screen from
# both, and composites Before/After pairs into <out-dir>/<screen>-diff.png.
# Must run under Xvfb with ImageMagick installed and the test DB reachable.
# Usage: scripts/ui-screenshots.sh <base-ref> <out-dir>
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
base_ref=$1
out=$(realpath -m "$2")

screens=$(scripts/ui-screens.sh "$base_ref")
if [ -z "$screens" ]; then echo "No UI screens affected; skipping."; exit 0; fi
echo "Screens: $screens"
mkdir -p "$out"

cargo build --features e2e-testing
cp target/debug/kade "$out/kade-after"

base_dir=$(mktemp -d)
git worktree add --detach "$base_dir" "$base_ref"
(cd "$base_dir" && cargo build --features e2e-testing)
cp "$base_dir/target/debug/kade" "$out/kade-before"
git worktree remove --force "$base_dir"

label() { # <in.png> <text> <out.png>
    convert "$1" -background '#222' -fill white -gravity north -splice 0x30 -annotate +0+6 "$2" "$3"
}

for screen in $screens; do
    for side in before after; do
        # One `wdio run` per capture: each needs a fresh app launch.
        SCREEN=$screen SHOT_OUT="$out/$screen-$side.png" KADE_BIN="$out/kade-$side" \
            npx wdio run wdio.screenshot.conf.ts || echo "capture failed: $screen/$side" >&2
    done
    if [ -s "$out/$screen-before.png" ] && [ -s "$out/$screen-after.png" ]; then
        label "$out/$screen-before.png" Before "$out/$screen-before-l.png"
        label "$out/$screen-after.png" After "$out/$screen-after-l.png"
        convert +append "$out/$screen-before-l.png" "$out/$screen-after-l.png" "$out/$screen-diff.png"
    fi
done
rm -f "$out/kade-before" "$out/kade-after" "$out"/*-l.png
