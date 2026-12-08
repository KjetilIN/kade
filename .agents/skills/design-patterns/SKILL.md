---
name: design-patterns
description: Review and refactor Kade using its Rust design patterns, layer boundaries, typed policies, and async state ownership.
---

# Design patterns in Kade

Trace the normal entry point and its callers. Identify the concrete maintenance or correctness problem, record the behavior callers depend on, and choose the smallest change that addresses it. Rank findings by severity with source locations, triggering conditions, impact, and verification status. Keep architecture proposals separate from implementation.

- **Adapter and Strategy.** Use the exhaustive provider enum dispatch and per-provider adapters in `src/agent/provider/mod.rs`. Preserve provider slugs, credential IDs, and wire selection. Use a trait when callers need actual substitution, as with the OS and in-memory implementations of `secrets::store::Store`.
- **Typed state and policy.** Follow `ModuleQuery` and `PermissionDecision` for distinct states and decisions. Keep policy pure and enforcement at the execution boundary. Preserve database read-only transactions alongside SQL classification. Map domain errors to existing messages at the caller.
- **Controller and async ownership.** Sessions own non-rendering orchestration and views wire controllers to components. Keep signal guards out of awaits, identify the owner of each mutation, and check whether a completion can overwrite newer state. Use the request tokens in `src/session/a2ui.rs` as a reference for superseded work.
- **Verification.** Use `dioxus-patterns` for UI conventions and `rust-verify` for checks. Verify each small change through its usual entry point and target uncovered regression cases.
