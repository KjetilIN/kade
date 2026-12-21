<div align="center">

<img src="docs/images/kade-hero.png" alt="kade: ask your database in plain English. An agent that reads the schema, runs read-only SQL and answers with real data." width="100%" />

# kade

**A minimal, AI-assisted SQL client for Postgres — written in Rust.**

[![CI](https://github.com/KjetilIN/kade/actions/workflows/ci.yml/badge.svg)](https://github.com/KjetilIN/kade/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/Rust-stable-orange?logo=rust)
![Dioxus](https://img.shields.io/badge/Dioxus-0.7-blue)
![Postgres](https://img.shields.io/badge/Postgres-supported-336791?logo=postgresql&logoColor=white)

**[Get started](#-getting-started)** · **[How it works](#how-it-works)** · **[Demos](#-demos)**

</div>

## What is kade?

Ask your database questions in plain English and watch the agent read the schema, run the SQL and answer with real data — or write the SQL yourself.

<table>
<tr>
<td width="33%" valign="top"><a href="docs/showcase/screenshots/ui/agent-answer-best-seller.png"><img src="docs/showcase/screenshots/ui/agent-answer-best-seller.png" alt="The agent's answer: the best-selling product with a table of its reviews" width="100%"></a><br><b>Ask</b><br>Plain-English questions, answered with SQL that runs against your database. You see every step.</td>
<td width="33%" valign="top"><a href="docs/showcase/screenshots/ui/diagram-relations-cardinality.png"><img src="docs/showcase/screenshots/ui/diagram-relations-cardinality.png" alt="The schema diagram with table cards, groups and cardinality labels on every relation" width="100%"></a><br><b>Explore</b><br>A live schema diagram with groups, join paths and the cardinality your data actually has.</td>
<td width="33%" valign="top"><a href="docs/showcase/screenshots/ui/editor-autocomplete.png"><img src="docs/showcase/screenshots/ui/editor-autocomplete.png" alt="The SQL editor suggesting a column name as you type" width="100%"></a><br><b>Write SQL</b><br>A real editor with autocomplete, inline errors and a fast results grid when you want control.</td>
</tr>
</table>

## How it works

<img src="docs/images/a2ui-loop.png" alt="The agent loop: the user asks a question, the agent calls read-only tools until it understands the database, then writes an a2ui JSON module. The app checks it, sends errors back to the model, and renders the module by running its queries itself." width="100%" />

1. **The agent calls tools for context.** It reads the schema, finds join paths and runs read-only queries until it understands the data.
2. **It answers with a module, not numbers.** The answer is a small a2ui JSON document: components from a catalog, bound to named read-only queries.
3. **The app checks it and runs the queries itself.** Errors go back to the model to fix, so every number on screen comes from your database. See [docs/a2ui.md](docs/a2ui.md).

## 🚀 Getting started

1. Install [Rust](https://rustup.rs/) and the Dioxus CLI: `cargo install dioxus-cli`.
2. Clone the repo and run `dx serve --platform desktop`.
3. *(Optional)* Start the sample database: `docker compose -f docker/docker-compose.yml up -d` (see [Local database](docs/local-database.md)).
4. Add an API key for the agent: Anthropic in **Settings → Providers → Anthropic** (or `ANTHROPIC_API_KEY`), an [OpenCode Go](https://opencode.ai/docs/go/) subscription key in **Settings → Providers → OpenCode Go** (or `OPENCODE_API_KEY`), or an OpenAI key in **Settings → Providers → OpenAI** (or `OPENAI_API_KEY`).
5. Create a project, switch the composer to **Agent** mode, pick a model with `/model` (`Cmd+M`), and ask a question.

### Install with cargo

If you have a Rust toolchain, you can build and install kade from [crates.io](https://crates.io/crates/kade-sql). The crate is called `kade-sql` because `kade` was taken, but the command it installs is `kade`:

```bash
cargo install kade-sql --locked
kade
```

This compiles the whole app from source, which takes a few minutes. On Linux you first need the WebKitGTK system libraries, for example on Debian/Ubuntu:

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

The app loads its styles and fonts from the installed crate's source folder (under `~/.cargo/registry`), so don't clear Cargo's cache while you use it this way.

## ✨ Features

### 🗺️ Schema diagram

**See how your data really connects.**

- **Auto-layout and domain groups** turn any schema into a readable map. The agent can group tables for you.
- **Observed cardinality** on every relation, profiled from your data, such as `1:N · avg 2.5`.
- **Join paths, saved views and notes.** See how two tables connect, keep the views you use, and annotate tables and columns.

### 🤖 Database agent

**Ask in plain English, see every step.**

- **Every tool call is visible**, with its SQL and output, and the run collapses to `N steps` above the answer.
- **Keep going.** Follow up, get small diagrams of the joined tables, and let it save notes it reuses in later chats.
- **Stay in control.** Switch models with `/model`, start over with `/clear`, and stop a turn at any time.

### 🧑‍💻 SQL editor and results

**Prefer SQL? It's a real editor.**

- **Autocomplete** for tables and columns, parse errors flagged as you type, and classified query errors with a suggested fix.
- **Schema browser** with approximate row counts. Click a name to insert it.
- **Results grid** with sort, resize, reorder, paging, cell detail, copy, and export to CSV or JSON.

### 🔒 Safe by design

**Point it at a real database.**

- **Read-only by default.** The agent's queries run in a Postgres `READ ONLY` transaction that is always rolled back.
- **You approve every change.** Statements that change data wait on a "Run this statement?" card (`⌘Y` to run). Running them without asking is opt-in.
- **Guarded and locked.** `UPDATE` or `DELETE` without `WHERE` asks first. Passwords and API keys live in the OS keychain, behind Touch ID or Windows Hello.

### 🎨 Made to fit you

**Your model, your theme, your keys.**

- **Dark and light themes** with four accent colours.
- **Anthropic, OpenAI or OpenCode Go**, with the model list fetched live. Switch with `/model` or `⌘M`.
- **A rebindable keymap** plus editor font size, tab width, query timeout and row limit.

## A word on the agent

Like any AI tool, it can get things wrong. It's read-only by default and asks before changing data, but which database you connect and which statements you approve is up to you, so review what it runs and keep backups of databases you care about.

## 🎬 Demos

<p align="center">
  <a href="docs/showcase/videos/long/l1-analyst-story.mp4">
    <img src="docs/showcase/previews/hero-l1.webp" alt="One analyst session: a question in plain English, the agent's tool calls with their SQL, an answer from real data, a follow-up with a diagram, the schema diagram with cardinality, and the SQL editor" width="100%" />
  </a>
</p>

<p align="center"><sub>One analyst session in 30 seconds · <a href="docs/showcase/videos/long/l1-analyst-story.mp4">▶ watch the full 60-second promo with sound</a></sub></p>

### Feature clips

<table>
<tr>
<td width="50%" valign="top"><a href="docs/showcase/videos/short/s-diagram-relations.mp4"><img src="docs/showcase/previews/feature-diagram.gif" alt="The schema diagram with domain groups, and the Relations overlay labelling every edge with its observed cardinality" width="100%" /></a><br><b>🗺️ Schema diagram</b><br><sub>▶ <a href="docs/showcase/videos/short/s-diagram-relations.mp4">Relations clip</a> · <a href="docs/showcase/videos/short/s-diagram-join-path.mp4">Join paths</a> · <a href="docs/showcase/videos/long/l2-diagram-deep-dive.mp4">Diagram deep-dive (62s)</a></sub></td>
<td width="50%" valign="top"><a href="docs/showcase/videos/short/s-agent-tool-run.mp4"><img src="docs/showcase/previews/feature-agent.gif" alt="A question, the agent's tool calls streaming in with their SQL and output, then the answer" width="100%" /></a><br><b>🤖 Database agent</b><br><sub>▶ <a href="docs/showcase/videos/short/s-agent-tool-run.mp4">Tool-run clip</a> · <a href="docs/showcase/videos/short/s-diagram-lasso-ask.mp4">Ask from the diagram</a> · <a href="docs/showcase/videos/long/l5-hard-question.mp4">A hard question (60s)</a></sub></td>
</tr>
<tr>
<td width="50%" valign="top"><a href="docs/showcase/videos/short/s-editor-autocomplete-errors.mp4"><img src="docs/showcase/previews/feature-sql.gif" alt="Table and column autocomplete in the SQL editor, and a parse error flagged inline before running" width="100%" /></a><br><b>🧑‍💻 SQL editor and results</b><br><sub>▶ <a href="docs/showcase/videos/short/s-editor-autocomplete-errors.mp4">Editor clip</a> · <a href="docs/showcase/videos/short/s-results-grid.mp4">Results grid</a> · <a href="docs/showcase/videos/long/l3-sql-power-user.mp4">SQL power user (60s)</a></sub></td>
<td width="50%" valign="top"><a href="docs/showcase/videos/short/s-editor-unsafe-guard.mp4"><img src="docs/showcase/previews/feature-safety.gif" alt="An UPDATE without a WHERE clause stopped by the Confirm Query dialog" width="100%" /></a><br><b>🔒 Safe by design</b><br><sub>▶ <a href="docs/showcase/videos/short/s-editor-unsafe-guard.mp4">Unsafe-query guard</a> · <a href="docs/showcase/videos/short/s-agent-errors-stop.mp4">Errors and stop</a> · <a href="docs/showcase/videos/long/l4-safe-agent.mp4">Safe by design (63s)</a></sub></td>
</tr>
<tr>
<td width="50%" valign="top"><a href="docs/showcase/videos/short/s-app-themes-accents.mp4"><img src="docs/showcase/previews/feature-you.gif" alt="Switching between dark and light themes and cycling the accent colour" width="100%" /></a><br><b>🎨 Made to fit you</b><br><sub>▶ <a href="docs/showcase/videos/short/s-app-themes-accents.mp4">Themes clip</a> · <a href="docs/showcase/videos/short/s-agent-model-picker.mp4">Model picker</a> · <a href="docs/showcase/videos/short/s-settings-keymap.mp4">Keymap</a></sub></td>
</tr>
</table>

### Promos

Four more one-minute promos, each about one side of kade. Click a card to play it with sound.

<table>
<tr>
<td width="50%" valign="top"><a href="docs/showcase/videos/long/l2-diagram-deep-dive.mp4"><img src="docs/showcase/previews/promo-l2.webp" alt="Diagram deep-dive" width="100%" /></a><br><b><a href="docs/showcase/videos/long/l2-diagram-deep-dive.mp4">Diagram deep-dive</a></b> · 62s<br><sub>Auto-layout, agent-made groups, observed cardinality, join paths, saved views and notes.</sub></td>
<td width="50%" valign="top"><a href="docs/showcase/videos/long/l5-hard-question.mp4"><img src="docs/showcase/previews/promo-l5.webp" alt="A hard question" width="100%" /></a><br><b><a href="docs/showcase/videos/long/l5-hard-question.mp4">A hard question</a></b> · 60s<br><sub>A long, multi-turn analysis with a recovered failure and a cohort-retention answer.</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><a href="docs/showcase/videos/long/l3-sql-power-user.mp4"><img src="docs/showcase/previews/promo-l3.webp" alt="SQL power user" width="100%" /></a><br><b><a href="docs/showcase/videos/long/l3-sql-power-user.mp4">SQL power user</a></b> · 60s<br><sub>Autocomplete, inline and classified errors, the results grid and the unsafe-query guard.</sub></td>
<td width="50%" valign="top"><a href="docs/showcase/videos/long/l4-safe-agent.mp4"><img src="docs/showcase/previews/promo-l4.webp" alt="Safe by design" width="100%" /></a><br><b><a href="docs/showcase/videos/long/l4-safe-agent.mp4">Safe by design</a></b> · 63s<br><sub>Keychain unlock, read-only queries, approval cards, stop and plain-language errors.</sub></td>
</tr>
</table>

### Connect, ask, go further

<table>
<tr>
<td width="33%" valign="top"><a href="docs/showcase/screenshots/ui/app-new-connection.png"><img src="docs/showcase/screenshots/ui/app-new-connection.png" alt="The New connection dialog with a successful connection test" width="100%"></a><br><b>1. Connect</b><br>Add a Postgres connection and test it. Passwords and API keys stay in your OS keychain.</td>
<td width="33%" valign="top"><a href="docs/showcase/screenshots/ui/agent-tool-run-expanded.png"><img src="docs/showcase/screenshots/ui/agent-tool-run-expanded.png" alt="The agent's tool calls, one expanded to show its SQL and output" width="100%"></a><br><b>2. Ask</b><br>The agent reads the schema, finds the joins and runs read-only queries. Each step shows its SQL and output.</td>
<td width="33%" valign="top"><a href="docs/showcase/screenshots/ui/agent-mini-diagram.png"><img src="docs/showcase/screenshots/ui/agent-mini-diagram.png" alt="A follow-up answer with a small diagram of the joined tables in the chat" width="100%"></a><br><b>3. Go further</b><br>Ask a follow-up, open the tables in the diagram, or take the SQL into the editor.</td>
</tr>
</table>

Plus [16 feature clips and 144 screenshots](docs/showcase/README.md) in the showcase.

<sub>The videos and screenshots are rendered from kade's UI code with numbers from the <a href="docs/local-database.md">sample database</a>, not screen-recorded. The prompts behind them are in <a href="docs/showcase/prompts/">docs/showcase/prompts</a>.</sub>

## 🛠️ Development

<details>
<summary>Build, test and lint commands</summary>

| Task | Command |
| --- | --- |
| Run the app | `dx serve --platform desktop` |
| Build | `cargo build` |
| Unit tests | `cargo test` |
| Lint | `cargo clippy --all-targets --all-features -- -D warnings` |
| Format | `cargo fmt` |
| End-to-end tests | `./scripts/run-e2e.sh` |

Unit tests never need a model or an API key; some e2e tests need the [sample database](docs/local-database.md) running.

**Built with:** [Dioxus](https://dioxuslabs.com/) (desktop UI), [sqlx](https://github.com/launchbadge/sqlx) (Postgres), [rig](https://github.com/0xPlaygrounds/rig) (LLM providers), [Tailwind CSS](https://tailwindcss.com/) and [keyring](https://github.com/hwchen/keyring-rs) (credential storage).

</details>

## 📚 Documentation

- [Architecture](docs/architecture.md): the layers, what lives where and how to open the interactive code map.
- [Local database](docs/local-database.md): the bundled sample Postgres and how to reset it.
- [a2ui modules](docs/a2ui.md): how the agent answers with interactive modules, and how to add a component.
- [Data storage](docs/data-storage.md): where projects, settings and credentials are kept.
- [Showcase](docs/showcase/README.md): promo videos, feature clips and screenshots, with the prompts used to make them.
- [Contributing guide](CONTRIBUTING.md): how to propose changes.
- [Changelog](CHANGELOG.md): what changed in each release.
- [Security policy](SECURITY.md): how to report a vulnerability privately.
- [Code of conduct](CODE_OF_CONDUCT.md).

## 🤝 Contributing

kade is a personal project, shared as open source: I built it as a tool for my own use. Issues and pull requests are welcome. Run `cargo fmt`, `cargo clippy` and `cargo test` before opening a PR, and see [CONTRIBUTING.md](CONTRIBUTING.md) for the details. kade is provided as is, under the [MIT license](LICENSE).

## 📄 License

MIT — see [LICENSE](LICENSE).
