# Architecture

kade is one Rust binary crate. Its top-level modules form layers, and **imports only point downward**: a module may use anything below it (skipping levels is fine) and nothing above it.

```mermaid
flowchart TB
    you([You])

    subgraph kade
        direction TB
        app["<b>app</b><br/>window, routes, menu, hotkeys"]
        views["<b>views</b><br/>Home and the project page"]
        components["<b>components</b><br/>everything drawn on screen"]
        session["<b>session</b><br/>controllers: agent turns, SQL runs, diagram"]
        contexts["<b>contexts</b><br/>app-wide requests: toasts, navigation, vault lock"]
        agent["<b>agent</b><br/>loop, tools, providers, models, answer modules"]
        theme["<b>theme</b><br/>colour themes"]
        state["<b>state</b><br/>projects, settings, diagram, notes"]
        db["<b>db</b><br/>connection, schema, results, query errors, profile"]
        sql["<b>sql</b><br/>lexer, parser, safety check, autocomplete"]
        secrets["<b>secrets</b><br/>credential vault"]
        markdown["<b>markdown</b><br/>agent-reply parsing"]
    end

    providers[(AI providers<br/>Anthropic, OpenAI, OpenCode Go)]
    postgres[(Your Postgres)]
    files[("~/.kade files")]
    keychain[(OS keychain)]

    you -->|uses| app
    app --> views --> components --> session --> contexts --> agent
    components --> markdown
    agent --> state
    agent --> db
    theme --> state --> db --> sql
    components -.-> theme
    db --> secrets
    agent --> secrets

    agent -->|HTTPS| providers
    db -->|SQL| postgres
    state -->|JSON| files
    secrets -->|keychain| keychain
```

The diagram shows each layer's nearest neighbours. The full rule, top to bottom:

`app` → `views` → `components` → `session` → `contexts` → `agent` → `theme` → `state` → `db` → `sql`, with `secrets` and `markdown` at the bottom (they import nothing from the crate).

`agent` and `state` are not peers: `agent` may use `state`, `state` never uses `agent`. Nothing below `components` builds markup or Tailwind classes.

## What lives where

| Module | What it does | Talks to |
|---|---|---|
| `app` | `Route`, the root `App` that provides every context, `AppLayout`, global hotkeys, the native menu, the Settings window. The only module that names routes. | |
| `views` | Routed pages. `ProjectPage` wires controllers to components; its effects are in `views/project/effects.rs`. | |
| `components` | UI, one folder per area: composer, transcript (with the answer-module renderers in `transcript/a2ui`), diagram, schema browser, results grid, dialogs, settings, UI kit. | |
| `session` | Non-rendering controllers the project page owns: agent turns, SQL runs, the diagram, model lists, answer-module queries (`ModuleHost`). | |
| `contexts` | Small app-wide context types: toasts, `Navigation`, vault lock, provider key status, one-shot `Trigger`s. | |
| `agent` | The database agent: `runtime` (loop, prompts, history), `tools`, `provider`, `models`, `transcript`, `a2ui` (UI blocks in replies), slash commands. | AI providers over HTTPS |
| `theme` | Colour tokens and the CSS variables built from settings. | |
| `state` | Files under `~/.kade/`: projects, settings and keymap, per-project diagram, notes and profile cache. | `~/.kade` files |
| `db` | Postgres driver, connection, schema snapshot and join paths, result rows and export, query-error explanations, data profile. | Your Postgres |
| `sql` | SQL text only: lexer, parser, statement splitting, read/write classification, highlighting, autocomplete. Never talks to a database. | |
| `secrets` | One OS keychain entry holding every password and API key, unlocked once per launch. | OS keychain |
| `markdown` | Parses agent replies into blocks the transcript renders. | |

See [Data storage](data-storage.md) for the files and the vault, and [a2ui](a2ui.md) for answer modules.

## How the layers stay apart

A few patterns keep imports pointing down. Reuse them before adding an upward import.

- **A trait owned by the lower layer.** `sql::autocomplete::SchemaNames` lets autocomplete read table and column names; `db` implements it for `SchemaSnapshot`.
- **Plain data below, meaning above.** `state` stores the selected model as text; `agent/models/settings.rs` adds `SettingsState::selected()` because only `agent` knows the providers. `theme` adds `root_style()` the same way.
- **A context provided from above.** `app` provides `contexts::Navigation`; dialogs and pages call `open_project` or `go_home` and never import `Route`.

## The interactive map

This page is the overview. The full map, down to single files and the arrows between them, is built with the [atlas](https://github.com/papapitufo/atlas) Claude Code plugin from `.atlas/model.json`, which is checked in:

```
/plugin marketplace add papapitufo/atlas
/plugin install atlas@atlas
/atlas
```

`/atlas` rebuilds the map from the real imports and opens it as a private page. The generated files in `.atlas/` are gitignored. When a change adds a module or moves files between areas, update `.atlas/model.json` and the diagram above in the same pull request (see the `architecture-map` skill).

## Checking the rule

Lists every import between top-level modules. Compare the output with the order above; an arrow pointing up is a bug.

```bash
for m in app views components session contexts agent theme state db sql secrets; do
  grep -rhoE "crate::(app|views|components|session|contexts|agent|theme|state|db|sql|secrets|markdown)\b" "src/$m" \
    | grep -v "crate::$m\$" | sort | uniq -c | sed "s/crate::/$m -> /"
done
```
