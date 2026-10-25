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
  <a href="docs/showcase/videos/long/l1-analyst-story.mp4">
    <img src="docs/showcase/previews/l1-analyst-story.gif" alt="The agent answers a follow-up and draws the tables it joined as a small diagram in the chat" width="85%" />
  </a>
</p>

<p align="center"><sub>Ask a question, watch every step, get an answer from your real data. <a href="docs/showcase/videos/long/l1-analyst-story.mp4">Watch the 60-second promo</a> · <a href="docs/showcase/README.md">see the full showcase</a>.</sub></p>

## 🎬 Showcase

Five short promos, each about a minute. Click a poster to play it.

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
<td width="50%" valign="top"><a href="docs/showcase/videos/long/l4-safe-agent.mp4"><img src="docs/showcase/posters/l4-safe-agent.jpg" alt="Safe agent" width="100%"></a><br><b>Safe by design</b><br><sub>Keychain unlock, read-only queries, approvals and clear errors.</sub></td>
<td width="50%" valign="top"><a href="docs/showcase/README.md#feature-clips"><img src="docs/showcase/previews/s-diagram-relations.gif" alt="Feature clips" width="100%"></a><br><b>16 feature clips and 100+ screenshots</b><br><sub>One feature per clip, plus full-window shots and close-ups. <a href="docs/showcase/README.md">Open the showcase</a>.</sub></td>
</tr>
</table>

<sub>The showcase videos and screenshots are rendered from kade's UI code with numbers from the sample database, not screen-recorded. The prompts behind them are in <a href="docs/showcase/prompts/">docs/showcase/prompts</a>.</sub>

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

1. Install [Rust](https://rustup.rs/) and the Dioxus CLI: `cargo install dioxus-cli`.
2. Clone the repo and run `dx serve --platform desktop`.
3. *(Optional)* Start the sample database: `docker compose -f docker/docker-compose.yml up -d` (see [Local database](docs/local-database.md)).
4. Add an API key for the agent: Anthropic in **Settings → Providers → Anthropic** (or `ANTHROPIC_API_KEY`), an [OpenCode Go](https://opencode.ai/docs/go/) subscription key in **Settings → Providers → OpenCode Go** (or `OPENCODE_API_KEY`), or an OpenAI key in **Settings → Providers → OpenAI** (or `OPENAI_API_KEY`).
5. Create a project, switch the composer to **Agent** mode, pick a model with `/model` (`Cmd+M`), and ask a question.

## 🛠️ Development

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

## 📚 Documentation

- [Local database](docs/local-database.md): the bundled sample Postgres and how to reset it.
- [Data storage](docs/data-storage.md): where projects, settings and credentials are kept.
- [Showcase](docs/showcase/README.md): promo videos, feature clips and screenshots, with the prompts used to make them.
- [Contributing guide](CONTRIBUTING.md): how to propose changes.

## 🤝 Contributing

Issues and pull requests are welcome. Run `cargo fmt`, `cargo clippy` and `cargo test` before opening a PR, and see [CONTRIBUTING.md](CONTRIBUTING.md) for the details.

## 📄 License

MIT — see [LICENSE](LICENSE).
