---
name: rust-verify
description: The exact fmt/clippy/test loop for the Kade repo. Run after every implementation change.
---

# Verify loop

Run in order from the repo root:

1. `cargo fmt --check` (fix with `cargo fmt`)
2. `cargo clippy --all-targets --all-features -- -D warnings`
3. `cargo test`
4. If the diff touches `src/components/**` or `src/views/**`: add or update a Rust e2e test
   under `tests/` covering the user-visible behavior (see AGENTS.md's `End-to-end tests`
   section for conventions/selectors), then run the suite: `cargo build --features
   e2e-testing && ./scripts/run-e2e.sh`. Always use `./scripts/run-e2e.sh` (never run more
   than one `tests/e2e_*.rs` file's worth of the suite via a single `cargo test`
   invocation) — it runs each e2e test file as its own process via a loop, which matters
   because the embedded driver launches one app instance per process, not per test file,
   and the app has no in-UI way back to the home screen. DB-backed assertions need a
   reachable Postgres (`docker/docker-compose.yml`); if none is reachable, skip just those
   assertions and say so.

If the diff adds or changes comments, check them against the `rust-style` skill before finishing.

`dx check` is optional: run it only if `dx` is installed (`command -v dx`); the repo does not require dx for checks.

Iterate until all are green, at most 3 attempts. If failures remain, stop and report them honestly (command + output summary); never claim green when it isn't. A change with no user-visible UI/behavior difference (pure internal refactor) doesn't need a new E2E spec — say so explicitly when that's why step 4 was skipped.
