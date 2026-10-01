# Kade

Minimal AI-assisted SQL client written in Rust with Dioxus 0.7 (desktop). Single binary crate `kade` (edition 2021, no workspace).

## Layout

- `src/main.rs` — entry, `Route` enum, `App` (context providers)
- `src/components/` — reusable UI (dialogs, nav, input, output canvas)
- `src/views/` — routed pages (`Home`, `ProjectPage`)
- `src/state/` — project state and persistence
- `src/db/` — database drivers (sqlx, postgres)
- `docker/` — local test database

## Commands

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

There are currently no tests; add one first when fixing a bug.

## Philosophy: small tasks only

The maintainer writes most of the code. AI handles only small, well-scoped, low-judgment tasks.

**In scope:** lint/clippy fixes, unit tests, small UI tweaks (copy, spacing, a single component's behavior), bug fixes with a regression test.

**Out of scope — ask specific questions and stop rather than guessing:** UX/design decisions, architecture changes, anything ambiguous. A small, clearly-justified dependency directly needed for the task is fine as long as the PR explains why; a new framework or major new capability is not — that's an architecture decision.

Keep diffs minimal.

## Unverified UI

Agents cannot see the rendered app directly, but agent-run.yml makes a best-effort attempt to build and screenshot the app headlessly (Xvfb) and post the image on the PR. Treat it as a starting point, not proof — any visual/UI change must still be listed as **not fully verified** in the PR description, and you should look at it yourself before merging.

## More

- Dioxus API notes and repo conventions: skill `dioxus-patterns`
- Verify loop: skill `rust-verify`
- Branch/commit/PR format: skill `issue-to-pr`
