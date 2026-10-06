---
name: ui-testing
description: WebdriverIO E2E conventions and gotchas for this repo's UI. Load before writing or updating a test under test/specs/.
---

# End-to-end tests (WebdriverIO v10 + @wdio/dioxus-service)

- Docs: https://webdriver.io/llms.txt - fetch the relevant page as Markdown (append `.md`) before using an API you are not sure about. Do not use APIs from WebdriverIO v8 or older.
- Config: `wdio.conf.ts`. Specs: `test/specs/*.e2e.ts`. Shared helpers: `test/support/` (e.g. `openSavedProject`, `selectByValue` — reuse these instead of duplicating selector logic).
- **Run the whole suite: `npm run wdio`** (wraps `scripts/run-e2e.sh`) — **never** run `npx wdio run wdio.conf.ts` directly for more than one spec file. The embedded driver launches the app once per `wdio run` *invocation*, not once per spec file, and this app has no in-UI way back to the home screen (no back button, and the webview's URL never changes for client-side routes — confirmed `browser.url()`/`browser.refresh()` can't reset the route either). Running multiple spec files in one invocation leaks whatever page the previous file ended on into the next file. `scripts/run-e2e.sh` runs each spec file as its own `wdio run` invocation to avoid this.
- Run a single spec directly (safe, since it's only one file): `npx wdio run wdio.conf.ts --spec test/specs/dialogs.e2e.ts`
- `wdio.conf.ts` seeds an isolated `$HOME` (via the dioxus service's `env.HOME`) with two fixture projects in `projects.json` before every run — `E2E Connected Project` (points at a real Postgres, env `TEST_DB_HOST`/`PORT`/`USER`/`PASSWORD`, defaults match `docker/docker-compose.yml`) and `E2E Unreachable Project` (points at `nonexistent.invalid`, which fails DNS near-instantly — don't use an unreachable host:port instead, that can hang 10+ seconds on a TCP timeout). The real dev machine's `~/.kade` is never touched.
- DB-backed assertions (a real "Connected" status, a results table) need a reachable Postgres: `docker compose -f docker/docker-compose.yml up -d` locally; CI seeds a `postgres:16-alpine` service container by running `docker/init/*.sql` by hand with `psql` (service containers start before checkout, so they can't mount repo files as `docker-entrypoint-initdb.d` the way docker-compose does).
- Tests are async: always `await` commands, e.g. `await $('button').click()`. Never use the removed sync mode.
- Prefer user-facing selectors: accessibility name or text (`$('aria/Submit')`, `$('button=Submit')`), then `data-testid`. Avoid XPath and generated CSS classes.
- Rely on auto-waiting and `expect-webdriverio` matchers (`await expect($('h1')).toHaveText('Welcome')`) instead of `browser.pause()`.
- `<select>` elements in this app use `oninput`, not `onchange` — `selectByAttribute`/`selectByVisibleText` only fire `change` in this webview and silently don't update the app's state. Use `test/support/select-input.ts`'s `selectByValue` instead.
- To explore the app or verify a selector, use the `wdio-mcp` MCP server.
- To drive the app from the shell, follow `.agents/skills/wdio-session/SKILL.md` (`npx wdio session`).
- When a test fails, read the DevTools trace in `test-results/` (see `transcript.md`) before changing code.
