#!/usr/bin/env bash
# Runs each WebdriverIO spec file as its own `wdio run` invocation.
#
# The embedded Dioxus driver launches the app once per `wdio run` process,
# not once per spec file. The app has no in-UI way back to the home screen
# (no back button, and the webview's URL never changes for client-side
# routes), so multiple spec files sharing one `wdio run` would leak page
# state from one file into the next. Running each file as a separate
# invocation gives every spec file a fresh app launch and a fresh seeded
# ~/.kade, matching how each file is actually written to be tested.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

status=0
for spec in test/specs/*.e2e.ts; do
    echo "=== $spec ==="
    npx wdio run wdio.conf.ts --spec "$spec" || status=1
done
exit "$status"
