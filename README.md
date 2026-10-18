<div align="center">

<img src="assets/icons/128x128@2x.png" alt="kade logo" width="96" />

# kade

**A minimal, AI-assisted SQL client for Postgres — written in Rust.**

Ask questions about your data in plain language, or write SQL yourself, in one fast desktop app.

[![CI](https://github.com/KjetilIN/kade/actions/workflows/ci.yml/badge.svg)](https://github.com/KjetilIN/kade/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/Rust-stable-orange?logo=rust)
![Dioxus](https://img.shields.io/badge/Dioxus-0.7-blue)
![Postgres](https://img.shields.io/badge/Postgres-supported-336791?logo=postgresql&logoColor=white)

</div>

<p align="center">
  <img src="docs/screenshots/agent-tool-run.png" alt="The agent reading the schema and querying the database to find the most bought product" width="49%" />
  &nbsp;
  <img src="docs/screenshots/agent-analysis.png" alt="The agent's answer: a Markdown analysis with sales and review tables" width="49%" />
</p>

<p align="center"><sub>Left: the agent reads the schema and runs read-only queries, step by step. Right: its answer, with tables, once the steps collapse.</sub></p>

## 🎬 Demo

<!--
  GitHub only plays videos inline when they're uploaded as attachments.
  For an inline player: drag docs/demos/demo-advanced-query.mp4 into any
  PR or issue comment box on GitHub, copy the user-attachments/assets/...
  URL it produces, and paste it on its own line below this comment.
-->

<p align="center">
  <a href="docs/demos/demo-advanced-query.mp4">
    <img src="docs/demos/demo-advanced-query.png" alt="Demo: the agent working through a cohort retention analysis, one tool call at a time" width="85%" />
  </a>
</p>

<p align="center"><a href="docs/demos/demo-advanced-query.mp4"><b>▶ Watch the demo (55 s)</b></a>: the agent working through a multi-step cohort retention analysis.</p>

## ✨ Key features

### 🤖 Database agent
- **Ask in plain language.** The agent reads your schema, writes SQL, runs it, and answers with real data.
- **Read-only by design.** Queries run in a Postgres `READ ONLY` transaction that is always rolled back, and only read statements are allowed.
- **See every step.** Each tool call shows its SQL and output. When the turn ends, the steps collapse to `N steps` above the answer.
- **Rich answers.** Replies render as Markdown, with tables and SQL highlighted like the editor.
- **Stay in control.** Stop a turn at any time, switch models with `/model`, and start over with `/clear`.
- **Clear errors.** Rate limits, overload, network problems and invalid keys get plain explanations, with a shortcut to Settings where it helps.

### 🧑‍💻 SQL editor
- Syntax highlighting, autocomplete for tables and columns, and inline parse errors as you type.
- Asks for confirmation before running statements that change or drop data.
- Errors are classified (e.g. *undefined relation*) and shown next to the failing statement.

### 📊 Results & schema
- A results table with sorting, resizable and reorderable columns, paging, and cell details.
- Export to CSV or JSON, or copy cells, rows and whole tables.
- A schema browser with tables, columns and approximate row counts. Click a name to insert it.

### 🎨 Made to fit you
- Dark and light themes, with a choice of accent colours.
- Editor font size, tab width, query timeout and row limit are all configurable.
- A rebindable keymap: `⌘N` new project, `⌘O` open project, `⌘R` refresh schema, `⌘M` switch model, `⌘,` Settings.

### 🔒 Secure by default
- Database passwords and API keys live in the OS credential store (macOS Keychain, Windows Credential Manager, Linux Secret Service), never in plain config files.

## 🚀 Getting started

### Prerequisites
- [Rust](https://rustup.rs/) (stable)
- [Dioxus CLI](https://dioxuslabs.com/): `cargo install dioxus-cli`
- Optional: Docker, for the bundled sample database

### Run

```bash
dx serve --platform desktop
```

### Set up the agent

1. Create an API key at [console.anthropic.com](https://console.anthropic.com).
2. In kade, open **Settings → Providers → Anthropic** (`⌘,`) and paste the key. It's stored in your system keychain.
3. Open a project, switch the composer to **Agent** mode, and ask away.

You can also set `ANTHROPIC_API_KEY` in your environment; it takes priority over a saved key.

### Try it on sample data

A disposable Postgres with a realistic e-commerce dataset (customers, orders, products, reviews, …) is included:

```bash
docker compose -f docker/docker-compose.yml up -d
```

Connect with host `localhost`, port `5432`, user `kade`, password `kade_dev_password`, database `kade`. See [Local database](#-local-database) for details.

## 🛠️ Development

| Task | Command |
| --- | --- |
| Run the app | `dx serve --platform desktop` |
| Build | `cargo build` |
| Unit tests | `cargo test` |
| Lint | `cargo clippy --all-targets --all-features -- -D warnings` |
| Format | `cargo fmt` |
| End-to-end tests | `./scripts/run-e2e.sh` |

Unit tests never need a model or an API key: the agent loop is tested against a scripted model. The e2e suite drives the real app through an embedded WebDriver. Start the sample database first, since some e2e tests connect to it. See [CONTRIBUTING.md](CONTRIBUTING.md) before opening a PR.

**Built with:** [Dioxus](https://dioxuslabs.com/) (desktop UI), [sqlx](https://github.com/launchbadge/sqlx) (Postgres), [rig](https://github.com/0xPlaygrounds/rig) (LLM providers), [Tailwind CSS](https://tailwindcss.com/) and [keyring](https://github.com/hwchen/keyring-rs) (credential storage).

## 💾 Data storage

Each project's non-sensitive metadata (name, host, port, username, database)
is stored at `~/.kade/projects/<id>/project.json`, and app settings at
`~/.kade/settings.json`.

Database passwords and the Anthropic API key are stored separately, in the
OS-native credential store, under the service name `kade`. A project's
`project.json` holds only a `credential_id` referencing its entry, never the
password itself.

If no credential store is available (e.g. a headless Linux environment with
no Secret Service running), `kade` falls back to keeping the password in
`project.json` rather than losing it, and logs a warning to stderr; it
retries moving the password to the credential store on every subsequent
save.

Deleting a project doesn't yet remove its credential-store entry, so an
orphaned credential can be left behind under the project's old id.

## 🐘 Local database

- `docker/docker-compose.yml` runs a single `postgres:16-alpine` container
  with a named volume for its data.
- `docker/init/*.sql` are standard Postgres init scripts, mounted into
  `/docker-entrypoint-initdb.d`. Postgres runs them in alphabetical order,
  but **only the first time the container starts against an empty volume.**
  - `01_schema.sql` creates the ~10-table e-commerce schema (customers,
    addresses, categories, products, suppliers, orders, order_items,
    payments, shipments, product_reviews).
  - `02_generator_pools.sql` loads reusable sample-value pools into a
    temporary `_gen` schema.
  - `03`–`10` seed the business tables in FK-dependency order using pure
    SQL (arrays + `random()`), with tens of thousands of rows on the larger
    tables.
  - `99_cleanup.sql` drops the `_gen` schema so only the business schema
    remains.

If port `5432` is already in use, override it:
`POSTGRES_PORT=5433 docker compose -f docker/docker-compose.yml up -d`.

```bash
# Wipe and reseed from scratch (e.g. after editing an init script)
docker compose -f docker/docker-compose.yml down -v
docker compose -f docker/docker-compose.yml up -d

# Stop without deleting the data
docker compose -f docker/docker-compose.yml down
```
