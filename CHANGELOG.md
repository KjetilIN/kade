# Changelog

All notable changes to kade are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and kade follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Entries after 0.1.0 are generated from merged pull requests with
[git-cliff](https://git-cliff.org/) (see `cliff.toml`).

## [Unreleased]

## [0.1.0] - 2026-10-25

The first public release: a minimal, AI-assisted SQL client for Postgres, built
with Rust and Dioxus as a desktop app for macOS, Windows and Linux.

### Added

#### Projects and connections
- Create, open, rename and delete projects, each with its own Postgres
  connection and state stored under `~/.kade/` (#23, #24, #65, #68, #71).
- Connection form with validation of host, port, user and password, and a
  connection test (#58, #60, #61).
- Native app menu with Home and Open Project, an app icon and packaging
  metadata for `dx bundle` (#62, #64).

#### SQL editor
- Hand-written SQL lexer and parser, with syntax highlighting and parse errors
  shown as you type (#192).
- Keyword, function, table and column autocomplete (#193).
- Classified query errors with a suggested fix, and a confirmation step before
  running `UPDATE` or `DELETE` without `WHERE` (#193, #204).
- Schema browser with tables grouped by schema, columns, types, primary keys,
  approximate row counts, search and refresh (`Cmd/Ctrl+R`). Clicking a name
  inserts it into the editor (#193).

#### Results
- Results grid with sorting, resizable and reorderable columns, pagination,
  virtualized rows and a detail view for long text, JSON and bytea values (#194).
- Copy a cell, row or whole table, and export results to CSV or JSON (#194).

#### Schema diagram
- Diagram tab that draws the database as an ER diagram, with auto-layout by
  foreign-key depth, saved positions, pan and zoom, filtering and a schema
  picker (#209).
- Join paths between tables, domain groups, notes on tables and columns, saved
  views, and observed cardinality on every relation (#209).

#### Agent
- Agent tab where you ask questions in plain English. The agent reads the
  schema, finds joins and runs SQL, and every tool call is shown with its SQL
  and output (#198, #200).
- Providers: Anthropic, OpenAI and OpenCode Go, with each provider's model list
  fetched live and cached for a day (#198, #199, #205, #207).
- `/model` picker (`Cmd/Ctrl+M`) and `/clear` (#197, #198).
- Agent-aware diagram: ask about a selection of tables, find join paths and get
  small diagrams of the joined tables in the chat (#209).
- Markdown replies rendered without raw HTML (#198).

#### Settings and theming
- Settings dialog with General, Appearance, Editor, Keymap and Agent pages
  (#72, #192, #204).
- Dark and light themes with accent colours (#63, #194).
- Rebindable keyboard shortcuts with conflict detection (#194).
- Editor font size, font family and tab width (#192).

### Security
- The agent's read queries run inside a Postgres `READ ONLY` transaction that
  is always rolled back (#198).
- Statements that change data wait for your approval in the chat. Running them
  without asking is an opt-in setting with its own confirmation (#204).
- Database passwords and API keys are stored in the OS credential store (macOS
  Keychain, Windows Credential Manager, Linux Secret Service) instead of
  plaintext JSON (#191), unlocked with Touch ID or Windows Hello where
  available (#209).

[Unreleased]: https://github.com/KjetilIN/kade/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/KjetilIN/kade/releases/tag/v0.1.0
