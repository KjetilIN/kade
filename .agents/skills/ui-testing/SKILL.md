---
name: ui-testing
description: Rust/fantoccini E2E conventions and gotchas for this repo's UI. Load before writing or updating a test under tests/.
---

# End-to-end tests (Rust + fantoccini)

- Shared harness: `tests/support/` — `process.rs` launches/kills the app and connects
  fantoccini to it, `fixtures.rs` seeds the isolated `$HOME`, `locator.rs` builds the
  WebdriverIO-sugar-equivalent XPath translations, `dom.rs` gives auto-waiting
  assertion/action helpers. Tests: `tests/e2e_*.rs` — one file per screen/flow, named
  after the thing it tests.
- **Run the whole suite: `./scripts/run-e2e.sh`** — **never** run more than one
  `cargo test --test <name>` file's worth of the suite without going through the script.
  The embedded driver launches the app once per *process*, not once per test file, and
  this app has no in-UI way back to the home screen (no back button, and the webview's
  URL never changes for client-side routes). Running multiple test files in one process
  leaks whatever page the previous file ended on into the next file.
  `scripts/run-e2e.sh` runs each e2e test file as its own `cargo test` invocation to avoid
  this.
- Run a single file directly (safe, since it's only one process):
  `cargo test --test e2e_dialogs --features e2e-testing -- --test-threads=1`
- `tests/support/fixtures.rs::seeded_home()` seeds an isolated `$HOME` with two fixture
  projects in `projects.json` before every run — `E2E Connected Project` (points at a real
  Postgres, env `TEST_DB_HOST`/`PORT`/`USER`/`PASSWORD`, defaults match
  `docker/docker-compose.yml`) and `E2E Unreachable Project` (points at
  `nonexistent.invalid`, which fails DNS near-instantly — don't use an unreachable
  host:port instead, that can hang 10+ seconds on a TCP timeout). The real dev machine's
  `~/.kade` is never touched.
- DB-backed assertions (a real "Connected" status, a results table) need a reachable
  Postgres: `docker compose -f docker/docker-compose.yml up -d` locally; CI seeds a
  `postgres:16-alpine` service container by running `docker/init/*.sql` by hand with
  `psql` (service containers start before checkout, so they can't mount repo files as
  `docker-entrypoint-initdb.d` the way docker-compose does).
- Selectors: the embedded driver only understands `css selector`/`xpath`/`link
  text`/`partial link text`/`tag name` on the wire — there's no WebdriverIO-style sugar.
  Prefer `tests/support/locator.rs`'s `text_exact(tag, text)`, `text_partial(tag, text)`,
  and `aria(label)` helpers (each returns an XPath string — wrap it in
  `fantoccini::Locator::XPath(&that_string)`) instead of hand-writing raw XPath. For plain
  CSS/id/attribute selectors (`#project-name`, `span[aria-label="Connected"]`,
  `.output-scroll`), use `fantoccini::Locator::Css(...)` directly.
- `tests/support/dom.rs` gives `expect-webdriverio`-style ergonomics with auto-waiting
  (polls up to 10s): `exists`/`not_exists`/`displayed` for presence assertions, `find`
  (panics if never found) and `find_all` (single-shot, matches `$$`), `set_value` (clears
  then types, matching `setValue`), `text_of`, `wait_for_text` (polls for a predicate on
  text — use for anything that updates asynchronously after an action), and
  `press_ctrl_enter` (keyboard action for the Cmd/Ctrl+Enter submit shortcut).
- To explore the app or verify a selector live, `.agents/skills/wdio-session/SKILL.md`'s
  `npx wdio session` still works — the embedded WebDriver driver and `wdio.conf.ts` are
  still installed and functional, just via the separate screenshot-harness path now. But a
  result from it must be hand-translated into a Rust test here per these conventions —
  it's no longer where a spec gets authored or exported directly.
- When a test fails, re-run just that file with `cargo test --test <name> --features
  e2e-testing -- --test-threads=1 --nocapture` to see the `eprintln!` step markers and the
  panic message/assertion diff.
