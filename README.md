# kade

`kade` is a Rust-based SQL client that is meant to be customizable and include AI-powered features.

## Setup

1. Install Rust (stable): https://rustup.rs/
2. Install Dioxus CLI:
   ```bash
   cargo install dioxus-cli
   ```

## Run locally

From the project root:

```bash
dx serve --platform desktop
```

## Build

```bash
cargo build
```

## Test

```bash
cargo test
```

## Data storage

Each project's non-sensitive metadata (name, host, port, username, database)
is stored at `~/.kade/projects/<id>/project.json`. Database passwords are
stored separately, in the OS-native credential store — macOS Keychain,
Windows Credential Manager, or the Linux Secret Service — under the service
name `kade`, keyed by the project's id. `project.json` holds only a
`credential_id` referencing that entry, never the password itself.

If no credential store is available on a machine (e.g. a headless Linux
environment with no Secret Service running), `kade` falls back to keeping
the password in `project.json` rather than losing it, and logs a warning to
stderr; it retries moving the password to the credential store on every
subsequent save.

Deleting a project should also delete its credential-store entry (tracked
alongside the delete-project feature, #9); until that lands, deleting a
project's folder can leave an orphaned credential behind under its old id.

## Local database

A disposable local Postgres instance, seeded with a realistic fake e-commerce
dataset, is available for testing SQL queries against.

### How it works

- `docker/docker-compose.yml` runs a single `postgres:16-alpine` container
  with a named volume for its data.
- `docker/init/*.sql` are standard Postgres init scripts, mounted into
  `/docker-entrypoint-initdb.d`. Postgres runs them in alphabetical order,
  but **only the first time the container starts against an empty volume.**
  In order: `01_schema.sql` creates the ~10-table e-commerce schema
  (customers, addresses, categories, products, suppliers, orders,
  order_items, payments, shipments, product_reviews); `02_generator_pools.sql`
  loads reusable sample-value pools (names, streets, cities, price ranges,
  review phrases, tracking prefixes) into a temporary `_gen` schema;
  `03`-`10` seed the business tables in FK-dependency order using pure SQL
  (arrays + `random()`, no external generator tooling) with tens of
  thousands of rows on the larger tables; `99_cleanup.sql` drops the `_gen`
  schema so only the clean business schema remains.

### Run it

```bash
docker compose -f docker/docker-compose.yml up -d
```

Connect with host `localhost`, port `5432`, user `kade`, password
`kade_dev_password`, database `kade` (e.g. `psql -h localhost -U kade -d kade`).
If port `5432` is already in use locally, override it: `POSTGRES_PORT=5433 docker compose -f docker/docker-compose.yml up -d`.

To wipe and reseed from scratch (e.g. after editing an init script):

```bash
docker compose -f docker/docker-compose.yml down -v
docker compose -f docker/docker-compose.yml up -d
```

To stop it without deleting the data:

```bash
docker compose -f docker/docker-compose.yml down
```
