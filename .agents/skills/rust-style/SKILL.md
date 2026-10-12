---
name: rust-style
description: Comment-style conventions for this repo's Rust code. Check against this before finishing any change that adds or edits comments.
---

# Comment style

- **Default: no comment.** A name/signature/types should carry the meaning. Only add one when
  deleting it would lose a genuinely non-obvious WHY — a hidden constraint, an invariant, a
  workaround for a specific bug, a rejected alternative and the failure mode it avoided, a
  subtle library/macro interaction. Never explain WHAT the code does.
- **No module-level `//!` doc comments.** None exist anywhere in `src/` — don't introduce the
  practice. A module's purpose comes from its file name, its types, and AGENTS.md's `## Layout`.
- **`///` doc comments** meet the same WHY-only bar everywhere, including `tests/support/`
  (shared helpers other agents call into without reading the body): a one-liner is earned only
  when it names a non-obvious external concept (e.g. "this is WebdriverIO's `setValue`, not
  `send_keys`"), never when it restates the function name.
- **Inline `//` comments** meet the same bar. Never a bare section-divider label (`// Footer`)
  above a block whose role is already obvious from its surrounding markup/classes — if you're
  tempted to add one, the code probably needs a named variable/function, not a comment.
- **Rule of thumb**: if removing the comment wouldn't confuse a future reader, remove it.

## Calibration anchors already in this codebase

Good (earn their place):
- `src/components/dialog/host.rs:24-28` — explains a rejected alternative and the exact failure
  mode it caused.
- `src/state/storage.rs`'s `path_in`/`is_valid_project_id` and `src/state/project.rs`'s
  `migrate_legacy` — each documents a policy/invariant/ordering guarantee invisible from the
  signature.
- `src/components/dialog/create_new_project.rs` — 658 lines, one comment. Let code read as its
  own documentation.

Bad (restate the obvious — don't write these):
- `/// Surface an error toast.` above `pub fn error(...)`.
- `// Title bar` / `// Body` / `// Footer` above already-self-evident markup blocks.
