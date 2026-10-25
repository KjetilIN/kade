//! Small schemas for tests.

use super::{ColumnInfo, ForeignKeyInfo, SchemaInfo, SchemaSnapshot, TableInfo};

/// A `public` table with `columns` (the first is the primary key) and one
/// single-column foreign key per `(column, referenced table)`.
pub fn table(name: &str, columns: &[&str], refs: &[(&str, &str)]) -> TableInfo {
    TableInfo {
        name: name.to_string(),
        columns: columns
            .iter()
            .enumerate()
            .map(|(index, column)| ColumnInfo {
                name: (*column).to_string(),
                data_type: "bigint".to_string(),
                is_primary_key: index == 0,
            })
            .collect(),
        approx_row_count: Some(10),
        foreign_keys: refs
            .iter()
            .map(|(column, target)| ForeignKeyInfo {
                name: format!("{name}_{column}_fkey"),
                columns: vec![(*column).to_string()],
                ref_schema: "public".to_string(),
                ref_table: (*target).to_string(),
                ref_columns: vec!["id".to_string()],
            })
            .collect(),
    }
}

pub fn snapshot(tables: Vec<TableInfo>) -> SchemaSnapshot {
    SchemaSnapshot {
        schemas: vec![SchemaInfo {
            name: "public".to_string(),
            tables,
        }],
    }
}

/// The docker seed database's shape: customers, addresses, orders with a
/// billing and a shipping address, order items, products, categories.
pub fn shop() -> SchemaSnapshot {
    snapshot(vec![
        table("customers", &["id", "email"], &[]),
        table(
            "addresses",
            &["id", "customer_id"],
            &[("customer_id", "customers")],
        ),
        table("categories", &["id", "name"], &[]),
        table(
            "products",
            &["id", "category_id"],
            &[("category_id", "categories")],
        ),
        table(
            "orders",
            &[
                "id",
                "customer_id",
                "billing_address_id",
                "shipping_address_id",
            ],
            &[
                ("customer_id", "customers"),
                ("billing_address_id", "addresses"),
                ("shipping_address_id", "addresses"),
            ],
        ),
        table(
            "order_items",
            &["id", "order_id", "product_id"],
            &[("order_id", "orders"), ("product_id", "products")],
        ),
        table("tags", &["id"], &[]),
    ])
}
