# Kade

Minimal AI-assisted SQL client written in Rust with Dioxus 0.7 (desktop). Single binary crate `kade` (edition 2021, no workspace).

## Layout

Layers depend downward only: `sql` ← `db` ← `agent`/`state` ← `session` ←
`components` ← `views` ← `app`. Nothing below `components` builds markup or
Tailwind classes.

- `src/main.rs` — module list and `main()`
- `src/app/` — `Route`, `App` (provides every context), `AppLayout`, global hotkeys, window configs, the Settings window, the native menu
- `src/contexts/` — app-wide context types (vault lock, Settings window, provider keys, toasts) and `Trigger` for "do this once" requests
- `src/views/` — routed pages (`Home`, `ProjectPage`; the page's effects live in `views/project/effects.rs`)
- `src/session/` — non-rendering controllers the project page owns: agent turns, the diagram, SQL runs, model lists
- `src/components/` — UI, one folder per area: `project/{composer,output,transcript,diagram,schema_browser}`, `dialog/`, `ui/` (buttons, fields, backdrop), `icons.rs`, `js.rs` (every `document::eval`), `syntax.rs` (highlight colors)
- `src/agent/` — `provider/` (one file per provider), `models/` (lists, cache, selection), `runtime/` (the loop, prompts, errors, history), `tools/` (one module per tool group), `transcript/`
- `src/db/` — `driver`, `connection`, `error`, `schema/` (snapshot, lookup, join paths), `result/` (rows, sort, export formats), `query_error/`, `profile/`
- `src/sql/` — lexer, parser, statement splitting/classification, highlighting, autocomplete
- `src/state/` — files under `~/.kade/`: projects, settings, keymap, per-project diagram/notes/profile
- `src/secrets/` — the OS credential vault and unlock prompt
- `src/markdown.rs`, `src/theme/` — agent-reply parsing, color themes
- `docker/` — local test database

Unit tests sit next to the code (`#[cfg(test)] mod tests`, or a `tests.rs`
for big modules). Shared schema fixtures: `db::schema::test_support`.

## Commands

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
./scripts/run-e2e.sh   # E2E UI tests (Rust) — see "End-to-end tests" below
```

## Styling

Tailwind CSS v4. Source: `tailwind.css` (repo root) — theme tokens live in its
`@theme {}` block (v4 has no `tailwind.config.js`). Compiled output:
`assets/tailwind.css`, loaded via `asset!()` in `src/main.rs`.

`assets/tailwind.css` is **gitignored build output, not checked in** — don't
commit it. `build.rs` regenerates it on every cargo build (so `dx serve`,
`dx build`, `dx bundle`, `cargo test` and CI all get fresh CSS) using the
project's own Tailwind CLI from `node_modules`. The only setup is running
`npm install` once; the build fails with a clear message if it's missing.
During `dx serve`, rsx-only edits hot-reload without a cargo rebuild — dx's
own Tailwind watcher picks up new classes there.

If you want to check the compiled output yourself without starting the app:

```bash
npm install     # first time only
npm run build:css
```

## Philosophy: small tasks only

The maintainer writes most of the code. AI handles only small, well-scoped, low-judgment tasks.

**In scope:** lint/clippy fixes, unit tests, small UI tweaks (copy, spacing, a single component's behavior), bug fixes with a regression test.

**Out of scope — ask specific questions and stop rather than guessing:** UX/design decisions, architecture changes, anything ambiguous. A small, clearly-justified dependency directly needed for the task is fine as long as the PR explains why; a new framework or major new capability is not — that's an architecture decision.

Keep diffs minimal.

## Unverified UI

The E2E suite (below) verifies *behavior* — clicks, form state, navigation, query results — but not visual appearance. There is no automated screenshot step. Any purely visual change (colors, spacing, layout polish) with no new E2E coverage must still be listed as **not fully verified** in the PR description, and you should look at it yourself before merging.

## End-to-end tests

**Any change under `src/components/**` or `src/views/**` needs a new or updated Rust e2e
test under `tests/`** — this is required by the `rust-verify` skill and checked in review,
not by CI (CI's `e2e` job only fails the build if the `tests/e2e_*.rs` files are removed
entirely). Unless the change has no user-visible behavior (pure internal refactor), in
which case say so in the PR instead. Conventions and gotchas: skill `ui-testing`.

## More

- Dioxus API notes and repo conventions: skill `dioxus-patterns`
- Verify loop: skill `rust-verify`
- End-to-end UI test conventions: skill `ui-testing`
- Branch/commit/PR format: skill `issue-to-pr`
