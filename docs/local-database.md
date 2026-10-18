# Local database

A disposable local Postgres instance, seeded with a realistic fake e-commerce
dataset, for trying kade and testing SQL queries against.

## How it works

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

## Run it

```bash
docker compose -f docker/docker-compose.yml up -d
```

Connect with host `localhost`, port `5432`, user `kade`, password
`kade_dev_password`, database `kade` (e.g. `psql -h localhost -U kade -d kade`).

If port `5432` is already in use, override it:
`POSTGRES_PORT=5433 docker compose -f docker/docker-compose.yml up -d`.

```bash
# Wipe and reseed from scratch (e.g. after editing an init script)
docker compose -f docker/docker-compose.yml down -v
docker compose -f docker/docker-compose.yml up -d

# Stop without deleting the data
docker compose -f docker/docker-compose.yml down
```
