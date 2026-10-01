---
name: rust-verify
description: The exact fmt/clippy/test loop for the Kade repo. Run after every implementation change.
---

# Verify loop

Run in order from the repo root:

1. `cargo fmt --check` (fix with `cargo fmt`)
2. `cargo clippy --all-targets --all-features -- -D warnings`
3. `cargo test`

`dx check` is optional: run it only if `dx` is installed (`command -v dx`); the repo does not require dx for checks.

Iterate until all are green, at most 3 attempts. If failures remain, stop and report them honestly (command + output summary); never claim green when it isn't. Visual UI changes cannot be verified here — say so.
