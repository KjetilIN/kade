# Kade

Minimal AI-assisted SQL client written in Rust with Dioxus 0.7 (desktop). Single binary crate `kade` (edition 2021, no workspace).

## Layout

Layers depend downward only: `sql` ← `db` ← `state` ← `theme` ← `agent` ←
`contexts` ← `session` ← `components` ← `views` ← `app`. `secrets` and
`markdown` sit at the bottom and import nothing from the crate. Nothing below
`components` builds markup or Tailwind classes. Diagram, per-module table and
the patterns that keep imports pointing down: [docs/architecture.md](docs/architecture.md).

**Before adding a module, moving a file between modules, or adding a
`use crate::<other module>` import, follow the `architecture-map` skill** — it
is required, like `rust-verify`: look at the map first, and update
`.atlas/model.json` and `docs/architecture.md` when the structure changes.

- `src/main.rs` — module list and `main()`
- `src/app/` — `Route`, `App` (provides every context), `AppLayout`, global hotkeys, window configs, the Settings window, the native menu
- `src/contexts/` — app-wide context types (vault lock, Settings window, provider keys, toasts, `Navigation`, hotkey requests) and `Trigger` for "do this once" requests
- `src/views/` — routed pages (`Home`, `ProjectPage`; the page's effects live in `views/project/effects.rs`)
- `src/session/` — non-rendering controllers the project page owns: agent turns, the diagram, SQL runs, model lists, and `a2ui.rs` (answer-module queries and `ModuleHost`)
- `src/components/` — UI, one folder per area: `project/{composer,output,transcript,diagram,schema_browser}` (answer-module renderers in `project/transcript/a2ui/`), `dialog/`, `home/`, `toast/`, `ui/` (buttons, fields, backdrop), `nav.rs` (project top bar), `unlock.rs`, `icons.rs`, `js.rs` (every `document::eval`), `syntax.rs` (highlight colors), `format.rs` (row estimates), `stylesheets.rs`
- `src/agent/` — `provider/` (one file per provider), `models/` (lists, cache, selection, and the settings' selected model), `runtime/` (the loop, prompts, errors, history), `tools/` (one module per tool group), `transcript/`, `a2ui/` (UI blocks in replies: parse, validate, bind), `commands.rs` (`/model`, `/clear`), `selection_context.rs` (diagram selection sent with a message)
- `src/db/` — `driver`, `connection`, `error`, `schema/` (snapshot, lookup, join paths), `result/` (rows, sort, export formats), `query_error/`, `profile/`
- `src/sql/` — lexer, parser, statement splitting/classification, highlighting, autocomplete
- `src/state/` — files under `~/.kade/`: projects, settings (which hold the keymap), per-project diagram/notes/profile
- `src/secrets/` — the OS credential vault and unlock prompt
- `src/markdown.rs`, `src/theme/` — agent-reply parsing, color themes
- `docker/` — local test database
- `benches/` — benchmark task format (`task/mod.rs`) and task files; checked by `tests/benchmark_task.rs`, no runner yet
- `.atlas/model.json` — the code map's grouping; `/atlas` builds the interactive map from it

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
`assets/tailwind.css`, loaded via `asset!()` in `src/components/stylesheets.rs`.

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
not by CI (CI does not run the E2E suite; run it locally with `./scripts/run-e2e.sh`). Unless the change has no user-visible behavior (pure internal refactor), in
which case say so in the PR instead. Conventions and gotchas: skill `ui-testing`.

## Showcase media (docs/showcase)

The videos, GIF previews, posters and screenshots in `docs/showcase/` are **rendered, not screen-recorded**. HTML scenes rebuild kade's UI from the real component markup, strings and design tokens, and every number on screen comes from read-only `SELECT`s against the docker sample DB. Videos and GIFs are stored with Git LFS (`.gitattributes`).

- **Prompts:** `docs/showcase/prompts/{long,short}/<id>.md` holds the `/brag` prompt for each video, the queries behind its numbers, a beat sheet and the music settings. To make a new or revised video, edit or add a prompt there and run `/brag` with it.
- **Render sources are not in the repo.** They live in the gitignored local folder `brag-output/showcase-src/`; see its `README.md`. If that folder is gone, the videos can only be regenerated from the prompts.
  - `kit/`: shared CSS, timeline engine (camera, cursor, captions, typing, hook/outro) and diagram builders.
  - `scenes/<id>.html`: one scene per video (`SCENE` config + `renderState(t)`).
  - `tools/build.sh <id> [video|shots|all]`: renders one scene into `docs/showcase/` (MP4, poster, GIF, 2× screenshots). `tools/gallery.py` regenerates `docs/showcase/README.md`.
- **To re-render:** start the sample DB (`docker compose -f docker/docker-compose.yml up -d`), then run `brag-output/showcase-src/tools/build.sh <id>`. It needs Node, Python 3, ffmpeg and a Playwright Chromium; the first run creates `.venv/` and `node_modules/`. Review frames with `node tools/shoot.js scenes/<id>.html stills .work/<id> <t> …`.
- **Rules when rendering:** never write to the DB (read-only queries only); don't invent numbers; don't show the unbuilt Local provider, Connections or Advanced settings pages; check the real component strings before changing a scene.

## More

- Design patterns and refactoring reviews: [design-patterns](.agents/skills/design-patterns/SKILL.md)

- Dioxus API notes and repo conventions: skill `dioxus-patterns`
- How the code connects, required before cross-module changes: skill `architecture-map`
- Verify loop: skill `rust-verify`
- End-to-end UI test conventions: skill `ui-testing`
- Branch/commit/PR format: skill `issue-to-pr`
