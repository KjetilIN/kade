#!/usr/bin/env bash
# Runs each Rust e2e test file as its own `cargo test` invocation — same
# reason as before: the embedded driver launches the app once per process,
# and the app has no in-UI way back to the home screen, so running multiple
# files in one process would leak state between them.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

status=0
for spec in tests/e2e_*.rs; do
    name="$(basename "$spec" .rs)"
    echo "=== $name ==="
    cargo test --test "$name" --features e2e-testing -- --test-threads=1 || status=1
done
exit "$status"
