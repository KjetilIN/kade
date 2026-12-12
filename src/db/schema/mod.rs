//! The database's schema as kade sees it: a snapshot of every schema,
//! table, column and foreign key the connected role can read, and what's
//! derived from it (name lookup, the foreign-key graph, join paths).

mod fetch;
mod graph;
mod lookup;
#[cfg(test)]
pub mod test_support;

pub use fetch::fetch_schema;
pub use graph::{
    column_list, describe_hop, incoming, join_paths, relations, to_join_path, JoinPath, Relation,
};
pub use lookup::{resolve_tables, subset};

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

/// `schema.table`, the key tables go by everywhere (the diagram, notes,
/// groups, the agent's tools).
pub fn table_key(schema: &str, table: &str) -> String {
    format!("{schema}.{table}")
}

/// A table key as shown to the user: without the default `public` schema.
/// Case matters, since `"PUBLIC"` would be a different schema.
pub fn display_table_name(key: &str) -> &str {
    key.strip_prefix("public.").unwrap_or(key)
}

impl SchemaSnapshot {
    /// Every table, paired with its schema's name.
    pub fn tables(&self) -> impl Iterator<Item = (&str, &TableInfo)> {
        self.schemas.iter().flat_map(|schema| {
            schema
                .tables
                .iter()
                .map(move |table| (schema.name.as_str(), table))
        })
    }

    /// Every table with its key and its schema's name.
    pub fn keyed_tables(&self) -> impl Iterator<Item = (String, &str, &TableInfo)> {
        self.tables()
            .map(|(schema, table)| (table_key(schema, &table.name), schema, table))
    }

    /// The table whose key is `key`.
    pub fn table(&self, key: &str) -> Option<&TableInfo> {
        self.tables()
            .find(|(schema, table)| table_key(schema, &table.name) == key)
            .map(|(_, table)| table)
    }
}

impl crate::sql::autocomplete::SchemaNames for SchemaSnapshot {
    fn table_names(&self) -> Vec<String> {
        self.tables().map(|(_, t)| t.name.clone()).collect()
    }

    fn column_names(&self, table: Option<&str>) -> Vec<String> {
        self.tables()
            .filter(|(_, t)| table.is_none_or(|name| t.name.eq_ignore_ascii_case(name)))
            .flat_map(|(_, t)| t.columns.iter().map(|c| c.name.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{shop, snapshot, table};
    use super::*;

    #[test]
    fn autocomplete_reads_table_and_column_names() {
        use crate::sql::autocomplete::SchemaNames;

        let schema = snapshot(vec![
            table("customers", &["id", "email"], &[]),
            table("orders", &["customer_id"], &[]),
        ]);
        assert_eq!(schema.table_names(), ["customers", "orders"]);
        assert_eq!(schema.column_names(Some("CUSTOMERS")), ["id", "email"]);
        assert_eq!(schema.column_names(None), ["id", "email", "customer_id"]);
    }

    #[test]
    fn keys_are_schema_dot_table() {
        assert_eq!(table_key("public", "orders"), "public.orders");
        assert_eq!(table_key("app", "a.b"), "app.a.b");
    }

    #[test]
    fn display_names_drop_only_the_public_schema() {
        assert_eq!(display_table_name("public.orders"), "orders");
        assert_eq!(display_table_name("PUBLIC.orders"), "PUBLIC.orders");
        assert_eq!(display_table_name("billing.invoices"), "billing.invoices");
        assert_eq!(display_table_name("orders"), "orders");
        assert_eq!(display_table_name("publicity.x"), "publicity.x");
        assert_eq!(display_table_name(""), "");
    }

    #[test]
    fn tables_are_listed_across_schemas_in_order() {
        let mut snap = snapshot(vec![table("a", &["id"], &[]), table("b", &["id"], &[])]);
        snap.schemas.push(SchemaInfo {
            name: "auth".into(),
            tables: vec![table("users", &["id"], &[])],
        });
        let keys: Vec<String> = snap.keyed_tables().map(|(key, _, _)| key).collect();
        assert_eq!(keys, ["public.a", "public.b", "auth.users"]);
        assert_eq!(snap.tables().count(), 3);
    }

    #[test]
    fn a_table_is_found_by_its_key() {
        let shop = shop();
        assert_eq!(
            shop.table("public.orders").map(|t| t.name.as_str()),
            Some("orders")
        );
        assert!(shop.table("orders").is_none());
        assert!(shop.table("public.nope").is_none());
    }

    #[test]
    fn foreign_key_columns_are_recognised() {
        let orders = table(
            "orders",
            &["id", "customer_id"],
            &[("customer_id", "customers")],
        );
        assert!(orders.is_foreign_key_column("customer_id"));
        assert!(!orders.is_foreign_key_column("id"));
    }
}
