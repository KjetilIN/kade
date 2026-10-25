<div align="center">

<img src="assets/icons/128x128@2x.png" alt="kade logo" width="96" />

# kade

**A minimal, AI-assisted SQL client for Postgres — written in Rust.**

Ask your database questions in plain English and watch the agent read the schema, run the SQL and answer with real data — or write the SQL yourself.

[![CI](https://github.com/KjetilIN/kade/actions/workflows/ci.yml/badge.svg)](https://github.com/KjetilIN/kade/actions/workflows/ci.yml)
![Rust](https://img.shields.io/badge/Rust-stable-orange?logo=rust)
![Dioxus](https://img.shields.io/badge/Dioxus-0.7-blue)
![Postgres](https://img.shields.io/badge/Postgres-supported-336791?logo=postgresql&logoColor=white)

**[▶ Watch the demo](docs/showcase/videos/long/l1-analyst-story.mp4)** · **[Get started](#-getting-started)** · **[Showcase](docs/showcase/README.md)**

</div>

<p align="center">
  <a href="docs/showcase/videos/short/s-agent-tool-run.mp4">
    <img src="docs/showcase/previews/s-agent-tool-run.gif" alt="A question in plain English, the agent's tool calls streaming in one by one with their SQL, then an answer with a table of real numbers" width="90%" />
  </a>
</p>

<p align="center"><sub>Ask a question → see every query the agent runs → get an answer from your real data.</sub></p>

## What is kade?

<table>
<tr>
<td width="33%" valign="top"><a href="docs/showcase/screenshots/ui/agent-answer-best-seller.png"><img src="docs/showcase/screenshots/ui/agent-answer-best-seller.png" alt="The agent's answer: the best-selling product with a table of its reviews" width="100%"></a><br><b>Ask</b><br>Plain-English questions, answered with SQL that runs against your database. You see every step.</td>
<td width="33%" valign="top"><a href="docs/showcase/screenshots/ui/diagram-relations-cardinality.png"><img src="docs/showcase/screenshots/ui/diagram-relations-cardinality.png" alt="The schema diagram with table cards, groups and cardinality labels on every relation" width="100%"></a><br><b>Explore</b><br>A live schema diagram with groups, join paths and the cardinality your data actually has.</td>
<td width="33%" valign="top"><a href="docs/showcase/screenshots/ui/editor-autocomplete.png"><img src="docs/showcase/screenshots/ui/editor-autocomplete.png" alt="The SQL editor suggesting a column name as you type" width="100%"></a><br><b>Write SQL</b><br>A real editor with autocomplete, inline errors and a fast results grid when you want control.</td>
</tr>
</table>

## How it works

<table>
<tr>
<td width="33%" valign="top"><a href="docs/showcase/screenshots/ui/app-new-connection.png"><img src="docs/showcase/screenshots/ui/app-new-connection.png" alt="The New connection dialog with a successful connection test" width="100%"></a><br><b>1. Connect</b><br>Add a Postgres connection and test it. Passwords and API keys stay in your OS keychain.</td>
<td width="33%" valign="top"><a href="docs/showcase/screenshots/ui/agent-tool-run-expanded.png"><img src="docs/showcase/screenshots/ui/agent-tool-run-expanded.png" alt="The agent's tool calls, one expanded to show its SQL and output" width="100%"></a><br><b>2. Ask</b><br>The agent reads the schema, finds the joins and runs read-only queries. Each step shows its SQL and output.</td>
<td width="33%" valign="top"><a href="docs/showcase/screenshots/ui/agent-mini-diagram.png"><img src="docs/showcase/screenshots/ui/agent-mini-diagram.png" alt="A follow-up answer with a small diagram of the joined tables in the chat" width="100%"></a><br><b>3. Go further</b><br>Ask a follow-up, open the tables in the diagram, or take the SQL into the editor.</td>
</tr>
</table>

## ✨ Features

### 🤖 Database agent

<table>
<tr>
<td width="55%" valign="top"><a href="docs/showcase/videos/short/s-diagram-lasso-ask.mp4"><img src="docs/showcase/previews/s-diagram-lasso-ask.gif" alt="Tables lassoed on the diagram, a question asked about them, and the agent answering in the chat" width="100%"></a><br><sub>▶ <a href="docs/showcase/videos/short/s-diagram-lasso-ask.mp4">Watch the clip</a></sub></td>
<td width="45%" valign="top">

- **Ask in plain English.** The agent reads your schema, writes SQL, runs it and answers with real data.
- **See every step.** Each tool call shows its SQL and output, then the run collapses to `N steps` above the answer.
- **Rich answers.** Markdown with tables, highlighted SQL and small diagrams of the tables it joined.
- **Keep going.** Follow up in the same conversation, or select tables on the diagram and ask about them.
- **It learns.** The agent can propose notes about your data; saved notes are shared with it in later chats.
- **Stay in control.** Stop a turn at any time, switch models with `/model`, and start over with `/clear`.

</td>
</tr>
</table>

### 🗺️ Schema diagram

<table>
<tr>
<td width="45%" valign="top">

- **Auto-layout** turns any schema into a readable map, with tables grouped into domains, which the agent can also do for you.
- **Observed cardinality.** Turn on Relations to label every edge with what your data really holds, such as `1:N · avg 2.5`.
- **Join paths.** Ask how two tables connect and the route lights up with the SQL to join them.
- **Saved views** narrow the diagram to the tables you care about.
- **Notes** on tables and columns, from you or the agent, show as badges on the cards.

</td>
<td width="55%" valign="top"><a href="docs/showcase/videos/short/s-diagram-relations.mp4"><img src="docs/showcase/previews/s-diagram-relations.gif" alt="The Relations overlay profiling the data and labelling each relation with its observed cardinality" width="100%"></a><br><sub>▶ <a href="docs/showcase/videos/short/s-diagram-relations.mp4">Watch the clip</a></sub></td>
</tr>
</table>

### 🧑‍💻 SQL editor

<table>
<tr>
<td width="55%" valign="top"><a href="docs/showcase/videos/short/s-editor-autocomplete-errors.mp4"><img src="docs/showcase/previews/s-editor-autocomplete-errors.gif" alt="Table and column autocomplete in the editor, and a parse error flagged inline before running" width="100%"></a><br><sub>▶ <a href="docs/showcase/videos/short/s-editor-autocomplete-errors.mp4">Watch the clip</a></sub></td>
<td width="45%" valign="top">

- Syntax highlighting, and autocomplete for tables and columns.
- Parse errors are flagged inline as you type.
- Query errors are classified, shown next to the failing statement, and come with a suggestion to fix them.
- A schema browser with approximate row counts. Click a name to insert it.

</td>
</tr>
</table>

### 📊 Results

<table>
<tr>
<td width="45%" valign="top">

- Sort, resize and reorder columns, and page through large results.
- Open any cell to read its full value.
- Copy a cell, a row or the whole table.
- Export to CSV or JSON.

</td>
<td width="55%" valign="top"><a href="docs/showcase/videos/short/s-results-grid.mp4"><img src="docs/showcase/previews/s-results-grid.gif" alt="The results grid being sorted, a column resized and reordered, a long cell opened, and the export menu" width="100%"></a><br><sub>▶ <a href="docs/showcase/videos/short/s-results-grid.mp4">Watch the clip</a></sub></td>
</tr>
</table>

### 🔒 Safe by design

<table>
<tr>
<td width="55%" valign="top"><a href="docs/showcase/videos/short/s-editor-unsafe-guard.mp4"><img src="docs/showcase/previews/s-editor-unsafe-guard.gif" alt="An UPDATE without a WHERE clause stopped by the Confirm Query dialog" width="100%"></a><br><sub>▶ <a href="docs/showcase/videos/short/s-editor-unsafe-guard.mp4">Watch the clip</a></sub></td>
<td width="45%" valign="top">

- **Read-only by default.** The agent's queries run in a Postgres `READ ONLY` transaction that is always rolled back.
- **You approve every change.** Statements that change data show a "Run this statement?" card labelled *Read*, *Changes rows* or *Destructive*. Approve with `⌘Y` or reject with `⌘N`. Running them without asking is an opt-in setting.
- **Guarded editor.** `UPDATE` or `DELETE` without a `WHERE` clause asks for confirmation first.
- **Secrets stay secret.** Passwords and API keys live in the OS credential store (macOS Keychain, Windows Credential Manager, Linux Secret Service), unlocked with Touch ID or Windows Hello.

</td>
</tr>
</table>

### 🎨 Made to fit you

<table>
<tr>
<td width="45%" valign="top">

- Dark and light themes, with a choice of four accent colours.
- Anthropic, OpenAI or OpenCode Go, with the model list fetched live. Switch with `/model` or `⌘M`.
- A rebindable keymap: `⌘N` new project, `⌘O` open project, `⌘R` refresh schema, `⌘,` Settings.
- Editor font size, tab width, query timeout and row limit are all configurable.

</td>
<td width="55%" valign="top"><a href="docs/showcase/videos/short/s-app-themes-accents.mp4"><img src="docs/showcase/previews/s-app-themes-accents.gif" alt="Switching between dark and light themes and cycling the accent colour" width="100%"></a><br><sub>▶ <a href="docs/showcase/videos/short/s-app-themes-accents.mp4">Watch the clip</a></sub></td>
</tr>
</table>

## 🎬 Watch the promos

Five one-minute promos. Click a poster to play it, or browse all [16 feature clips and 144 screenshots](docs/showcase/README.md).

<table>
<tr>
<td width="50%" valign="top"><a href="docs/showcase/videos/long/l1-analyst-story.mp4"><img src="docs/showcase/posters/l1-analyst-story.jpg" alt="Analyst story" width="100%"></a><br><b>Analyst story</b><br><sub>Ask, follow up, save a note, explore the diagram, write SQL.</sub></td>
<td width="50%" valign="top"><a href="docs/showcase/videos/long/l5-hard-question.mp4"><img src="docs/showcase/posters/l5-hard-question.jpg" alt="A hard question" width="100%"></a><br><b>A hard question</b><br><sub>A long, multi-turn analysis with a recovered failure.</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><a href="docs/showcase/videos/long/l2-diagram-deep-dive.mp4"><img src="docs/showcase/posters/l2-diagram-deep-dive.jpg" alt="Diagram deep-dive" width="100%"></a><br><b>Diagram deep-dive</b><br><sub>Groups, observed cardinality, join paths, views and notes.</sub></td>
<td width="50%" valign="top"><a href="docs/showcase/videos/long/l3-sql-power-user.mp4"><img src="docs/showcase/posters/l3-sql-power-user.jpg" alt="SQL power user" width="100%"></a><br><b>SQL power user</b><br><sub>Autocomplete, inline errors, the results grid and the unsafe-query guard.</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><a href="docs/showcase/videos/long/l4-safe-agent.mp4"><img src="docs/showcase/posters/l4-safe-agent.jpg" alt="Safe by design" width="100%"></a><br><b>Safe by design</b><br><sub>Keychain unlock, read-only queries, approvals and clear errors.</sub></td>
<td width="50%" valign="top"><a href="docs/showcase/README.md"><img src="docs/showcase/screenshots/ui/diagram-join-path.png" alt="The full showcase" width="100%"></a><br><b>The full showcase</b><br><sub>16 feature clips, 91 screenshots and 53 close-ups. <a href="docs/showcase/README.md">Open it</a>.</sub></td>
</tr>
</table>

<sub>The videos and screenshots are rendered from kade's UI code with numbers from the <a href="docs/local-database.md">sample database</a>, not screen-recorded. The prompts behind them are in <a href="docs/showcase/prompts/">docs/showcase/prompts</a>.</sub>

## 🚀 Getting started

1. Install [Rust](https://rustup.rs/) and the Dioxus CLI: `cargo install dioxus-cli`.
2. Clone the repo and run `dx serve --platform desktop`.
3. *(Optional)* Start the sample database: `docker compose -f docker/docker-compose.yml up -d` (see [Local database](docs/local-database.md)).
4. Add an API key for the agent: Anthropic in **Settings → Providers → Anthropic** (or `ANTHROPIC_API_KEY`), an [OpenCode Go](https://opencode.ai/docs/go/) subscription key in **Settings → Providers → OpenCode Go** (or `OPENCODE_API_KEY`), or an OpenAI key in **Settings → Providers → OpenAI** (or `OPENAI_API_KEY`).
5. Create a project, switch the composer to **Agent** mode, pick a model with `/model` (`Cmd+M`), and ask a question.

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

- [Local database](docs/local-database.md): the bundled sample Postgres and how to reset it.
- [Data storage](docs/data-storage.md): where projects, settings and credentials are kept.
- [Showcase](docs/showcase/README.md): promo videos, feature clips and screenshots, with the prompts used to make them.
- [Contributing guide](CONTRIBUTING.md): how to propose changes.

## 🤝 Contributing

Issues and pull requests are welcome. Run `cargo fmt`, `cargo clippy` and `cargo test` before opening a PR, and see [CONTRIBUTING.md](CONTRIBUTING.md) for the details.

## 📄 License

MIT — see [LICENSE](LICENSE).
