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

/// Fetches every schema/table/column (with primary-key flags) the connected
/// role can see. A failure here (e.g. the connection drops mid-query) fails
/// the whole fetch; per-table privilege gaps don't, since Postgres already
/// filters those out of `information_schema` rather than erroring.
pub async fn fetch_schema(pool: &PgPool) -> Result<SchemaSnapshot, sqlx::Error> {
    let rows = sqlx::query(SCHEMA_QUERY).fetch_all(pool).await?;
    Ok(build_snapshot(&rows))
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
            columns: vec![],
            approx_row_count: None,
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
}
