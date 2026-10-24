//! Finding tables by the names people and models use for them.

use std::collections::HashSet;

use super::{table_key, SchemaInfo, SchemaSnapshot, TableInfo};

/// Every table named `wanted`, compared case-insensitively against both
/// `table` and `schema.table`. A bare name can match one table per schema.
pub fn resolve_tables<'a>(
    snapshot: &'a SchemaSnapshot,
    wanted: &str,
) -> Vec<(&'a str, &'a TableInfo)> {
    let wanted = wanted.trim();
    snapshot
        .tables()
        .filter(|(schema, table)| {
            table.name.eq_ignore_ascii_case(wanted)
                || table_key(schema, &table.name).eq_ignore_ascii_case(wanted)
        })
        .collect()
}

/// The snapshot with only the tables whose key is in `keys`. Foreign keys
/// are kept as they are, including ones pointing outside the subset.
pub fn subset(snapshot: &SchemaSnapshot, keys: &HashSet<String>) -> SchemaSnapshot {
    SchemaSnapshot {
        schemas: snapshot
            .schemas
            .iter()
            .map(|schema| SchemaInfo {
                name: schema.name.clone(),
                tables: schema
                    .tables
                    .iter()
                    .filter(|table| keys.contains(&table_key(&schema.name, &table.name)))
                    .cloned()
                    .collect(),
            })
            .filter(|schema| !schema.tables.is_empty())
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{shop, snapshot, table};
    use super::*;

    fn names(found: &[(&str, &TableInfo)]) -> Vec<String> {
        found
            .iter()
            .map(|(schema, table)| table_key(schema, &table.name))
            .collect()
    }

    #[test]
    fn tables_resolve_by_bare_or_qualified_name_ignoring_case() {
        let shop = shop();
        assert_eq!(names(&resolve_tables(&shop, " Orders ")), ["public.orders"]);
        assert_eq!(
            names(&resolve_tables(&shop, "public.ORDER_ITEMS")),
            ["public.order_items"]
        );
        assert!(resolve_tables(&shop, "nope").is_empty());
    }

    #[test]
    fn a_bare_name_matches_one_table_per_schema() {
        let mut snap = snapshot(vec![table("users", &["id"], &[])]);
        snap.schemas.push(SchemaInfo {
            name: "auth".to_string(),
            tables: vec![table("users", &["id"], &[])],
        });
        assert_eq!(
            names(&resolve_tables(&snap, "users")),
            ["public.users", "auth.users"]
        );
        assert_eq!(names(&resolve_tables(&snap, "auth.users")), ["auth.users"]);
    }

    #[test]
    fn a_subset_keeps_only_the_named_tables_and_drops_empty_schemas() {
        let mut snap = shop();
        snap.schemas.push(SchemaInfo {
            name: "auth".to_string(),
            tables: vec![table("users", &["id"], &[])],
        });
        let wanted: HashSet<String> = ["public.orders".to_string(), "public.nope".to_string()]
            .into_iter()
            .collect();
        let cut = subset(&snap, &wanted);
        assert_eq!(cut.schemas.len(), 1);
        assert_eq!(names(&cut.tables().collect::<Vec<_>>()), ["public.orders"]);
        // Keys out of the subset are kept as they were.
        assert_eq!(cut.schemas[0].tables[0].foreign_keys.len(), 3);
    }

    #[test]
    fn an_empty_subset_is_an_empty_snapshot() {
        assert_eq!(subset(&shop(), &HashSet::new()), SchemaSnapshot::default());
    }
}
