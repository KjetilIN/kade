---
name: architecture-map
description: Required before any change that adds a module, moves a file between modules, or adds a `use crate::<other module>` import. Look at how the code connects first, keep imports pointing down the layers, and keep the map current.
---

# Architecture map

Kade's modules are layers and imports only point downward. Look at the map before you change how modules connect; do not infer the structure from the one file you are editing.

## Before the change

1. Read `docs/architecture.md`: the layer diagram, the "What lives where" table and the three patterns under "How the layers stay apart".
2. If the atlas plugin is installed, run `/atlas` and open the box you are about to touch. Check which arrows enter and leave it. Without the plugin, run the command under "Checking the rule" in `docs/architecture.md` and read the lines for your module.
3. Place the change: name the module the new code belongs in and the modules it will import. Every one of those must sit below it in this order:

   `app` → `views` → `components` → `session` → `contexts` → `agent` → `theme` → `state` → `db` → `sql`, then `secrets` and `markdown`.

If the code you need lives in a layer above, do not import upward. Use one of the existing patterns: a trait owned by the lower layer (`sql::autocomplete::SchemaNames`), plain data below with its meaning added above (`agent/models/settings.rs`), or a context provided from above (`contexts::Navigation`). If none fits, stop and ask: a new layer or a changed order is an architecture decision.

## After the change

1. Run the "Checking the rule" command again. No arrow may point up and no two modules may import each other.
2. If you added, moved or renamed a module or file, update `.atlas/model.json` (paths and a note of ten words or fewer for a file with no opening comment) and rebuild with `/atlas` until it reports 0 unplaced.
3. If a top-level module or an arrow between layers appeared or went away, update the Mermaid diagram and the table in `docs/architecture.md`, and the Layout list in `AGENTS.md`.
4. In the pull request, say which arrow the change adds, or that it adds none.

A change inside one module that adds no cross-module import needs step 1 of "Before the change" only.
