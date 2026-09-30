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

The maintainer writes most of the code. AI handles only small, well-scoped, low-judgment tasks. If an issue involves UX/design decisions, architecture, new dependencies, or is ambiguous: do not guess — ask specific questions and stop. Never add dependencies. Keep diffs minimal.

## Unverified UI

Agents cannot see the rendered app. Any visual/UI change must be listed as **not verified** in the PR description.

## More

- Dioxus API notes and repo conventions: skill `dioxus-patterns`
- Verify loop: skill `rust-verify`
- Branch/commit/PR format: skill `issue-to-pr`
