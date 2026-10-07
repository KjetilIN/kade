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
npm run wdio   # E2E UI tests — see "End-to-end tests" below
```

## Styling

Tailwind CSS v4. Source: `tailwind.css` (repo root) — theme tokens live in its
`@theme {}` block (v4 has no `tailwind.config.js`). Compiled output:
`assets/tailwind.css`, loaded via `asset!()` in `src/main.rs`.

`assets/tailwind.css` is **gitignored build output, not checked in** — don't
commit it. `dx serve`/`dx build` regenerate it automatically on every run
(Dioxus auto-detects the root `tailwind.css` and recompiles it with its own
bundled Tailwind CLI), so local dev needs no extra step. CI regenerates it
too, via an explicit `npm run build:css` step in every job that compiles the
Rust binary without going through `dx build` (`clippy`, `test`, `e2e`).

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

The E2E suite (below) verifies *behavior* — clicks, form state, navigation, query results — but not visual appearance. agent-run.yml also makes a best-effort attempt to build and screenshot the app headlessly (Xvfb) and post the image on the PR; treat that as a starting point, not proof. Any purely visual change (colors, spacing, layout polish) with no new E2E coverage must still be listed as **not fully verified** in the PR description, and you should look at it yourself before merging.

## End-to-end tests

**Any change under `src/components/**` or `src/views/**` needs a new or updated spec under
`test/specs/`** — this is required by the `rust-verify` skill and checked by `@reviewer`,
not by CI (CI's `e2e` job only fails the build if the `test/specs/` suite is removed
entirely). Unless the change has no user-visible behavior (pure internal refactor), in
which case say so in the PR instead. Conventions and gotchas: skill `ui-testing`.

## More

- Dioxus API notes and repo conventions: skill `dioxus-patterns`
- Verify loop: skill `rust-verify`
- End-to-end UI test conventions: skill `ui-testing`
- Branch/commit/PR format: skill `issue-to-pr`
