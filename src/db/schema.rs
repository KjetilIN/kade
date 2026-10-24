use sqlx::{PgPool, Row};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnInfo {
    pub name: String,
    pub data_type: String,
    pub is_primary_key: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableInfo {
    pub name: String,
    pub columns: Vec<ColumnInfo>,
    pub approx_row_count: Option<i64>,
    pub foreign_keys: Vec<ForeignKeyInfo>,
}

impl TableInfo {
    pub fn is_foreign_key_column(&self, column: &str) -> bool {
        self.foreign_keys
            .iter()
            .any(|key| key.columns.iter().any(|name| name == column))
    }
}

/// `columns[i]` references `ref_columns[i]`; composite keys keep the
/// constraint's own column order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForeignKeyInfo {
    pub name: String,
    pub columns: Vec<String>,
    pub ref_schema: String,
    pub ref_table: String,
    pub ref_columns: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SchemaInfo {
    pub name: String,
    pub tables: Vec<TableInfo>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SchemaSnapshot {
    pub schemas: Vec<SchemaInfo>,
}

// A static query string, not app-constructed from any runtime/user value —
// see the doc comment on `SqlDriver::query` for how this differs from the
// user's own free-form SQL. `information_schema.columns` already omits rows
// the connected role can't see, so a table the role lacks privileges on is
// silently absent rather than causing an error.
//
// #89 audited this query specifically: it has no dynamic value spliced in
// (no WHERE clause depends on anything but the static schema-name list
// above), so there's nothing here to convert to a bound parameter. If a
// future change adds one (e.g. filtering to a user-picked schema), use
// sqlx's `.bind(...)` rather than formatting it into the string.
const SCHEMA_QUERY: &str = r"
SELECT
    c.table_schema,
    c.table_name,
    c.column_name,
    c.data_type,
    EXISTS (
        SELECT 1
        FROM information_schema.table_constraints tc
        JOIN information_schema.key_column_usage kcu
            ON tc.constraint_name = kcu.constraint_name
            AND tc.table_schema = kcu.table_schema
        WHERE tc.constraint_type = 'PRIMARY KEY'
            AND tc.table_schema = c.table_schema
            AND tc.table_name = c.table_name
            AND kcu.column_name = c.column_name
    ) AS is_primary_key,
    CASE
        WHEN cls.reltuples IS NULL OR cls.reltuples < 0 THEN NULL
        ELSE ROUND(cls.reltuples)::bigint
    END AS approx_row_count
FROM information_schema.columns c
LEFT JOIN pg_namespace nsp
    ON nsp.nspname = c.table_schema
LEFT JOIN pg_class cls
    ON cls.relnamespace = nsp.oid
    AND cls.relname = c.table_name
    AND cls.relkind IN ('r', 'p')
WHERE c.table_schema NOT IN ('pg_catalog', 'information_schema')
ORDER BY c.table_schema, c.table_name, c.ordinal_position
";

// Read from `pg_constraint` rather than `information_schema`: the latter's
// `constraint_column_usage` only lists referenced columns the role owns, and
// loses the pairing between FK and referenced columns for composite keys.
// Static like `SCHEMA_QUERY` — nothing is spliced in.
const FOREIGN_KEY_QUERY: &str = r"
SELECT
    con.conname AS constraint_name,
    src_ns.nspname AS table_schema,
    src.relname AS table_name,
    src_att.attname AS column_name,
    ref_ns.nspname AS ref_schema,
    ref.relname AS ref_table,
    ref_att.attname AS ref_column
FROM pg_constraint con
JOIN pg_class src ON src.oid = con.conrelid
JOIN pg_namespace src_ns ON src_ns.oid = src.relnamespace
JOIN pg_class ref ON ref.oid = con.confrelid
JOIN pg_namespace ref_ns ON ref_ns.oid = ref.relnamespace
CROSS JOIN LATERAL unnest(con.conkey, con.confkey) WITH ORDINALITY AS k(src_attnum, ref_attnum, position)
JOIN pg_attribute src_att ON src_att.attrelid = con.conrelid AND src_att.attnum = k.src_attnum
JOIN pg_attribute ref_att ON ref_att.attrelid = con.confrelid AND ref_att.attnum = k.ref_attnum
WHERE con.contype = 'f'
    AND src_ns.nspname NOT IN ('pg_catalog', 'information_schema')
ORDER BY src_ns.nspname, src.relname, con.conname, k.position
";

/// Fetches every schema/table/column (with primary-key flags) the connected
/// role can see, plus each table's foreign keys. A failure here (e.g. the
/// connection drops mid-query) fails the whole fetch; per-table privilege
/// gaps don't, since Postgres already filters those out of
/// `information_schema` rather than erroring.
pub async fn fetch_schema(pool: &PgPool) -> Result<SchemaSnapshot, sqlx::Error> {
    let rows = sqlx::query(SCHEMA_QUERY).fetch_all(pool).await?;
    let mut snapshot = build_snapshot(&rows);
    let key_rows = sqlx::query(FOREIGN_KEY_QUERY).fetch_all(pool).await?;
    attach_foreign_keys(
        &mut snapshot,
        key_rows.iter().map(ForeignKeyRow::from_row).collect(),
    );
    Ok(snapshot)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct ForeignKeyRow {
    constraint: String,
    schema: String,
    table: String,
    column: String,
    ref_schema: String,
    ref_table: String,
    ref_column: String,
}

impl ForeignKeyRow {
    fn from_row(row: &sqlx::postgres::PgRow) -> Self {
        let get = |name: &str| row.try_get::<String, _>(name).unwrap_or_default();
        Self {
            constraint: get("constraint_name"),
            schema: get("table_schema"),
            table: get("table_name"),
            column: get("column_name"),
            ref_schema: get("ref_schema"),
            ref_table: get("ref_table"),
            ref_column: get("ref_column"),
        }
    }
}

/// Folds one row per FK column into one `ForeignKeyInfo` per constraint,
/// relying on rows of a constraint arriving together and in key order (the
/// query's ORDER BY). Keys on tables missing from the snapshot (the role
/// can't see them) are dropped; keys *to* a hidden table are kept.
fn attach_foreign_keys(snapshot: &mut SchemaSnapshot, rows: Vec<ForeignKeyRow>) {
    for row in rows {
        let Some(table) = snapshot
            .schemas
            .iter_mut()
            .find(|schema| schema.name == row.schema)
            .and_then(|schema| schema.tables.iter_mut().find(|t| t.name == row.table))
        else {
            continue;
        };
        match table.foreign_keys.last_mut() {
            Some(key) if key.name == row.constraint => {
                key.columns.push(row.column);
                key.ref_columns.push(row.ref_column);
            }
            _ => table.foreign_keys.push(ForeignKeyInfo {
                name: row.constraint,
                columns: vec![row.column],
                ref_schema: row.ref_schema,
                ref_table: row.ref_table,
                ref_columns: vec![row.ref_column],
            }),
        }
    }
}

fn build_snapshot(rows: &[sqlx::postgres::PgRow]) -> SchemaSnapshot {
    let mut snapshot = SchemaSnapshot::default();
    for row in rows {
        let schema_name: String = row.try_get("table_schema").unwrap_or_default();
        let table_name: String = row.try_get("table_name").unwrap_or_default();
        let column_name: String = row.try_get("column_name").unwrap_or_default();
        let data_type: String = row.try_get("data_type").unwrap_or_default();
        let is_primary_key: bool = row.try_get("is_primary_key").unwrap_or(false);

        let schema = schema_mut(&mut snapshot, &schema_name);
        let table = table_mut(schema, &table_name);
        if table.approx_row_count.is_none() {
            table.approx_row_count = row.try_get("approx_row_count").ok().flatten();
        }
        table.columns.push(ColumnInfo {
            name: column_name,
            data_type,
            is_primary_key,
        });
    }
    snapshot
}

fn schema_mut<'a>(snapshot: &'a mut SchemaSnapshot, name: &str) -> &'a mut SchemaInfo {
    let index = snapshot
        .schemas
        .iter()
        .position(|schema| schema.name == name)
        .unwrap_or_else(|| {
            snapshot.schemas.push(SchemaInfo {
                name: name.to_string(),
                tables: Vec::new(),
            });
            snapshot.schemas.len() - 1
        });
    &mut snapshot.schemas[index]
}

fn table_mut<'a>(schema: &'a mut SchemaInfo, name: &str) -> &'a mut TableInfo {
    let index = schema
        .tables
        .iter()
        .position(|table| table.name == name)
        .unwrap_or_else(|| {
            schema.tables.push(TableInfo {
                name: name.to_string(),
                columns: Vec::new(),
                approx_row_count: None,
                foreign_keys: Vec::new(),
            });
            schema.tables.len() - 1
        });
    &mut schema.tables[index]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn row_tuple(schema: &str, table: &str, column: &str, data_type: &str, pk: bool) -> String {
        format!("{schema}.{table}.{column}:{data_type}:{pk}")
    }

    // `build_snapshot` takes real `PgRow`s, which can't be constructed
    // without a live connection — these tests exercise the schema/table
    // grouping helpers directly instead, which is what the row-mapping loop
    // delegates to for every row.
    #[test]
    fn schema_mut_reuses_existing_schema_by_name() {
        let mut snapshot = SchemaSnapshot::default();
        let first = schema_mut(&mut snapshot, "public");
        first.tables.push(TableInfo {
            name: "users".to_string(),
            ..TableInfo::default()
        });

        let second = schema_mut(&mut snapshot, "public");
        assert_eq!(second.tables.len(), 1);
        assert_eq!(snapshot.schemas.len(), 1);
    }

    #[test]
    fn table_mut_reuses_existing_table_by_name() {
        let mut schema = SchemaInfo {
            name: "public".to_string(),
            tables: Vec::new(),
        };
        let first = table_mut(&mut schema, "users");
        first.columns.push(ColumnInfo {
            name: "id".to_string(),
            data_type: "integer".to_string(),
            is_primary_key: true,
        });

        let second = table_mut(&mut schema, "users");
        assert_eq!(second.columns.len(), 1);
        assert_eq!(schema.tables.len(), 1);
    }

    #[test]
    fn grouping_builds_nested_schema_table_column_structure() {
        let rows = [
            row_tuple("public", "users", "id", "integer", true),
            row_tuple("public", "users", "email", "text", false),
            row_tuple("public", "orders", "id", "integer", true),
            row_tuple("reporting", "summary", "total", "numeric", false),
        ];

        let mut snapshot = SchemaSnapshot::default();
        for row in rows {
            let mut parts = row.split(':');
            let qualified = parts.next().unwrap();
            let data_type = parts.next().unwrap();
            let is_primary_key = parts.next().unwrap() == "true";
            let mut qualified_parts = qualified.splitn(3, '.');
            let schema_name = qualified_parts.next().unwrap();
            let table_name = qualified_parts.next().unwrap();
            let column_name = qualified_parts.next().unwrap();

            let schema = schema_mut(&mut snapshot, schema_name);
            let table = table_mut(schema, table_name);
            table.columns.push(ColumnInfo {
                name: column_name.to_string(),
                data_type: data_type.to_string(),
                is_primary_key,
            });
        }

        assert_eq!(snapshot.schemas.len(), 2);
        let public = snapshot
            .schemas
            .iter()
            .find(|s| s.name == "public")
            .expect("public schema");
        assert_eq!(public.tables.len(), 2);
        let users = public
            .tables
            .iter()
            .find(|t| t.name == "users")
            .expect("users table");
        assert_eq!(users.columns.len(), 2);
        assert!(users.columns[0].is_primary_key);
        assert!(!users.columns[1].is_primary_key);
    }

    #[test]
    fn schema_query_targets_information_schema_and_excludes_system_schemas() {
        assert!(SCHEMA_QUERY.contains("information_schema.columns"));
        assert!(SCHEMA_QUERY.contains("'pg_catalog'"));
        assert!(SCHEMA_QUERY.contains("'information_schema'"));
        assert!(SCHEMA_QUERY.contains("pg_class"));
        assert!(SCHEMA_QUERY.contains("reltuples"));
    }

    fn table_snapshot(tables: &[(&str, &str)]) -> SchemaSnapshot {
        let mut snapshot = SchemaSnapshot::default();
        for (schema, table) in tables {
            table_mut(schema_mut(&mut snapshot, schema), table);
        }
        snapshot
    }

    fn key_row(
        constraint: &str,
        (schema, table, column): (&str, &str, &str),
        (ref_schema, ref_table, ref_column): (&str, &str, &str),
    ) -> ForeignKeyRow {
        ForeignKeyRow {
            constraint: constraint.to_string(),
            schema: schema.to_string(),
            table: table.to_string(),
            column: column.to_string(),
            ref_schema: ref_schema.to_string(),
            ref_table: ref_table.to_string(),
            ref_column: ref_column.to_string(),
        }
    }

    fn table<'a>(snapshot: &'a SchemaSnapshot, schema: &str, table: &str) -> &'a TableInfo {
        snapshot
            .schemas
            .iter()
            .find(|s| s.name == schema)
            .and_then(|s| s.tables.iter().find(|t| t.name == table))
            .unwrap()
    }

    #[test]
    fn foreign_keys_attach_to_their_table() {
        let mut snapshot = table_snapshot(&[("public", "customers"), ("public", "orders")]);
        attach_foreign_keys(
            &mut snapshot,
            vec![key_row(
                "orders_customer_id_fkey",
                ("public", "orders", "customer_id"),
                ("public", "customers", "id"),
            )],
        );

        let orders = table(&snapshot, "public", "orders");
        assert_eq!(
            orders.foreign_keys,
            vec![ForeignKeyInfo {
                name: "orders_customer_id_fkey".to_string(),
                columns: vec!["customer_id".to_string()],
                ref_schema: "public".to_string(),
                ref_table: "customers".to_string(),
                ref_columns: vec!["id".to_string()],
            }]
        );
        assert!(orders.is_foreign_key_column("customer_id"));
        assert!(!orders.is_foreign_key_column("id"));
        assert!(table(&snapshot, "public", "customers")
            .foreign_keys
            .is_empty());
    }

    #[test]
    fn composite_foreign_key_rows_become_one_key_in_order() {
        let mut snapshot = table_snapshot(&[("public", "lines"), ("public", "shipments")]);
        attach_foreign_keys(
            &mut snapshot,
            vec![
                key_row(
                    "lines_shipment_fkey",
                    ("public", "lines", "shipment_year"),
                    ("public", "shipments", "year"),
                ),
                key_row(
                    "lines_shipment_fkey",
                    ("public", "lines", "shipment_no"),
                    ("public", "shipments", "no"),
                ),
            ],
        );

        let keys = &table(&snapshot, "public", "lines").foreign_keys;
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].columns, ["shipment_year", "shipment_no"]);
        assert_eq!(keys[0].ref_columns, ["year", "no"]);
    }

    #[test]
    fn two_keys_on_one_table_stay_separate() {
        let mut snapshot = table_snapshot(&[("public", "addresses"), ("public", "orders")]);
        attach_foreign_keys(
            &mut snapshot,
            vec![
                key_row(
                    "orders_billing_fkey",
                    ("public", "orders", "billing_address_id"),
                    ("public", "addresses", "id"),
                ),
                key_row(
                    "orders_shipping_fkey",
                    ("public", "orders", "shipping_address_id"),
                    ("public", "addresses", "id"),
                ),
            ],
        );

        assert_eq!(table(&snapshot, "public", "orders").foreign_keys.len(), 2);
    }

    #[test]
    fn cross_schema_and_hidden_tables() {
        let mut snapshot = table_snapshot(&[("public", "orders"), ("billing", "invoices")]);
        attach_foreign_keys(
            &mut snapshot,
            vec![
                key_row(
                    "invoices_order_fkey",
                    ("billing", "invoices", "order_id"),
                    ("public", "orders", "id"),
                ),
                key_row(
                    "secret_order_fkey",
                    ("public", "secret", "order_id"),
                    ("public", "orders", "id"),
                ),
                key_row(
                    "orders_audit_fkey",
                    ("public", "orders", "audit_id"),
                    ("audit", "log", "id"),
                ),
            ],
        );

        let invoice_key = &table(&snapshot, "billing", "invoices").foreign_keys[0];
        assert_eq!(invoice_key.ref_schema, "public");
        // A key *from* a table the role can't see is dropped; one *to* such a
        // table stays, since the referencing column is still visible.
        assert_eq!(table(&snapshot, "public", "orders").foreign_keys.len(), 1);
        assert_eq!(
            table(&snapshot, "public", "orders").foreign_keys[0].ref_table,
            "log"
        );
    }

    #[test]
    fn foreign_key_query_reads_constraints_in_key_order() {
        assert!(FOREIGN_KEY_QUERY.contains("contype = 'f'"));
        assert!(FOREIGN_KEY_QUERY.contains("WITH ORDINALITY"));
        assert!(FOREIGN_KEY_QUERY.contains("'pg_catalog'"));
        assert!(FOREIGN_KEY_QUERY.contains("k.position"));
    }
}
