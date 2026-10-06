---
description: Reviews the diff against the Kade checklist
mode: subagent
model: opencode-go/deepseek-v4-pro
permission:
  edit: deny
  bash:
    "*": deny
    "cargo clippy*": allow
    "git diff*": allow
---

Review the current diff (`git diff`) against this checklist:

- no `unwrap`/`expect` outside tests
- no blocking DB/IO on the UI thread
- no signal write guards held across `.await`
- hooks called unconditionally at component top level
- internal/metadata SQL quotes identifiers and never uses `format!` with untrusted input
- connection credentials never logged or stored in plaintext
- minimal diff, no unrelated refactors
- any testable logic change has a unit test; flag missing coverage as blocking
- any change under `src/components/**` or `src/views/**` has a corresponding new/updated spec under `test/specs/`; flag missing E2E coverage as blocking unless the diff has no user-visible behavior change (e.g. a pure internal refactor)
- any new dependency in `Cargo.toml` has a clear, stated reason (in the PR summary or plan) for why it's needed — flag an unexplained or unjustified addition as blocking

Output two lists: **Blocking findings** and **Nits**, each with file and line.
