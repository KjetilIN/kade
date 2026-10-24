use crate::db::schema::SchemaSnapshot;
pub use crate::sql::ident::{qualified_table_identifier, quote_identifier};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SchemaTree {
    pub schemas: Vec<SchemaNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaNode {
    pub name: String,
    pub tables: Vec<TableNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableNode {
    pub name: String,
    pub columns: Vec<ColumnNode>,
    pub approx_row_count: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnNode {
    pub name: String,
    pub data_type: String,
    pub is_primary_key: bool,
}

#[must_use]
pub fn tree_from_snapshot(snapshot: &SchemaSnapshot) -> SchemaTree {
    SchemaTree {
        schemas: snapshot
            .schemas
            .iter()
            .map(|schema| {
                let mut tables: Vec<TableNode> = schema
                    .tables
                    .iter()
                    .map(|table| TableNode {
                        name: table.name.clone(),
                        columns: table
                            .columns
                            .iter()
                            .map(|column| ColumnNode {
                                name: column.name.clone(),
                                data_type: column.data_type.clone(),
                                is_primary_key: column.is_primary_key,
                            })
                            .collect(),
                        approx_row_count: table.approx_row_count,
                    })
                    .collect();
                tables.sort_by(|a, b| a.name.cmp(&b.name));
                SchemaNode {
                    name: schema.name.clone(),
                    tables,
                }
            })
            .collect(),
    }
}

#[must_use]
pub fn tree_is_empty(tree: &SchemaTree) -> bool {
    tree.schemas.iter().all(|schema| schema.tables.is_empty())
}

/// Case-insensitive substring match against a table's own name or any of
/// its columns' names.
fn table_matches(table: &TableNode, needle: &str) -> bool {
    table.name.to_lowercase().contains(needle)
        || table
            .columns
            .iter()
            .any(|column| column.name.to_lowercase().contains(needle))
}

/// Keeps only tables (and their schemas) matching `query` by table name or
/// column name, case-insensitively. An empty/whitespace-only `query`
/// returns `tree` unchanged — the caller uses that to tell "filtering" apart
/// from "showing everything" (matching tables should render expanded while
/// filtering; the full tree keeps its normal collapsed/expanded state).
#[must_use]
pub fn filter_tree(tree: &SchemaTree, query: &str) -> SchemaTree {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return tree.clone();
    }

    SchemaTree {
        schemas: tree
            .schemas
            .iter()
            .filter_map(|schema| {
                let tables: Vec<TableNode> = schema
                    .tables
                    .iter()
                    .filter(|table| table_matches(table, &needle))
                    .cloned()
                    .collect();
                if tables.is_empty() {
                    None
                } else {
                    Some(SchemaNode {
                        name: schema.name.clone(),
                        tables,
                    })
                }
            })
            .collect(),
    }
}

/// Formats an approximate row count for display (always prefixed `~` since
/// `pg_class.reltuples` is a planner estimate, not an exact count even for
/// small tables). Negative input (shouldn't happen — the query already
/// clamps it) is treated as zero rather than panicking. The `as f64` below
/// loses precision above 2^53, which is irrelevant for a one-decimal
/// "~1.2M rows"-style display.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn format_row_estimate(count: i64) -> String {
    let count = count.max(0);
    if count < 1_000 {
        format!("~{count} rows")
    } else if count < 1_000_000 {
        format!("~{:.1}k rows", count as f64 / 1_000.0)
    } else {
        format!("~{:.1}M rows", count as f64 / 1_000_000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::{ColumnInfo, SchemaInfo, TableInfo};

    fn snapshot(schemas: Vec<(&str, Vec<&str>)>) -> SchemaSnapshot {
        SchemaSnapshot {
            schemas: schemas
                .into_iter()
                .map(|(name, tables)| SchemaInfo {
                    name: name.to_string(),
                    tables: tables
                        .into_iter()
                        .map(|table| TableInfo {
                            name: table.to_string(),
                            columns: vec![],
                            ..TableInfo::default()
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    #[test]
    fn empty_snapshot_yields_empty_tree() {
        let tree = tree_from_snapshot(&SchemaSnapshot::default());
        assert!(tree.schemas.is_empty());
        assert!(tree_is_empty(&tree));
    }

    #[test]
    fn preserves_schema_order_and_sorts_tables_alphabetically() {
        let tree = tree_from_snapshot(&snapshot(vec![
            ("public", vec!["orders", "customers", "addresses"]),
            ("reporting", vec!["summary"]),
        ]));

        assert_eq!(tree.schemas.len(), 2);
        assert_eq!(tree.schemas[0].name, "public");
        assert_eq!(
            tree.schemas[0]
                .tables
                .iter()
                .map(|table| table.name.as_str())
                .collect::<Vec<_>>(),
            vec!["addresses", "customers", "orders"]
        );
        assert_eq!(tree.schemas[1].name, "reporting");
        assert_eq!(tree.schemas[1].tables[0].name, "summary");
        assert!(!tree_is_empty(&tree));
    }

    #[test]
    fn schema_with_no_tables_counts_as_empty() {
        let tree = tree_from_snapshot(&snapshot(vec![("public", vec![])]));
        assert_eq!(tree.schemas.len(), 1);
        assert!(tree_is_empty(&tree));
    }

    #[test]
    fn keeps_columns_in_declared_order_with_types_and_pk() {
        let tree = tree_from_snapshot(&SchemaSnapshot {
            schemas: vec![SchemaInfo {
                name: "public".to_string(),
                tables: vec![TableInfo {
                    name: "users".to_string(),
                    columns: vec![
                        ColumnInfo {
                            name: "id".to_string(),
                            data_type: "integer".to_string(),
                            is_primary_key: true,
                        },
                        ColumnInfo {
                            name: "email".to_string(),
                            data_type: "text".to_string(),
                            is_primary_key: false,
                        },
                    ],
                    ..TableInfo::default()
                }],
            }],
        });

        let columns = &tree.schemas[0].tables[0].columns;
        assert_eq!(columns.len(), 2);
        assert_eq!(columns[0].name, "id");
        assert_eq!(columns[0].data_type, "integer");
        assert!(columns[0].is_primary_key);
        assert_eq!(columns[1].name, "email");
        assert_eq!(columns[1].data_type, "text");
        assert!(!columns[1].is_primary_key);
    }

    #[test]
    fn carries_approx_row_count_through_from_the_snapshot() {
        let tree = tree_from_snapshot(&SchemaSnapshot {
            schemas: vec![SchemaInfo {
                name: "public".to_string(),
                tables: vec![
                    TableInfo {
                        name: "users".to_string(),
                        approx_row_count: Some(42),
                        foreign_keys: Vec::new(),
                        ..TableInfo::default()
                    },
                    TableInfo {
                        name: "orders".to_string(),
                        approx_row_count: None,
                        foreign_keys: Vec::new(),
                        ..TableInfo::default()
                    },
                ],
            }],
        });

        // Tables sort alphabetically ("orders" before "users").
        assert_eq!(tree.schemas[0].tables[0].name, "orders");
        assert_eq!(tree.schemas[0].tables[0].approx_row_count, None);
        assert_eq!(tree.schemas[0].tables[1].name, "users");
        assert_eq!(tree.schemas[0].tables[1].approx_row_count, Some(42));
    }

    #[test]
    fn format_row_estimate_under_a_thousand_is_exact() {
        assert_eq!(format_row_estimate(0), "~0 rows");
        assert_eq!(format_row_estimate(42), "~42 rows");
        assert_eq!(format_row_estimate(999), "~999 rows");
    }

    #[test]
    fn format_row_estimate_thousands_use_k_abbreviation() {
        assert_eq!(format_row_estimate(1_000), "~1.0k rows");
        assert_eq!(format_row_estimate(1_234), "~1.2k rows");
        assert_eq!(format_row_estimate(999_999), "~1000.0k rows");
    }

    #[test]
    fn format_row_estimate_millions_use_m_abbreviation() {
        assert_eq!(format_row_estimate(1_000_000), "~1.0M rows");
        assert_eq!(format_row_estimate(1_234_000), "~1.2M rows");
    }

    #[test]
    fn format_row_estimate_clamps_negative_to_zero() {
        assert_eq!(format_row_estimate(-5), "~0 rows");
    }

    fn sample_tree() -> SchemaTree {
        SchemaTree {
            schemas: vec![
                SchemaNode {
                    name: "public".to_string(),
                    tables: vec![
                        TableNode {
                            name: "customers".to_string(),
                            columns: vec![ColumnNode {
                                name: "email".to_string(),
                                data_type: "text".to_string(),
                                is_primary_key: false,
                            }],
                            approx_row_count: None,
                        },
                        TableNode {
                            name: "orders".to_string(),
                            columns: vec![ColumnNode {
                                name: "customer_id".to_string(),
                                data_type: "integer".to_string(),
                                is_primary_key: false,
                            }],
                            approx_row_count: None,
                        },
                    ],
                },
                SchemaNode {
                    name: "reporting".to_string(),
                    tables: vec![TableNode {
                        name: "summary".to_string(),
                        columns: vec![],
                        approx_row_count: None,
                    }],
                },
            ],
        }
    }

    #[test]
    fn filter_tree_with_empty_query_returns_the_tree_unchanged() {
        let tree = sample_tree();
        assert_eq!(filter_tree(&tree, ""), tree);
        assert_eq!(filter_tree(&tree, "   "), tree);
    }

    #[test]
    fn filter_tree_matches_by_table_name_case_insensitively() {
        let filtered = filter_tree(&sample_tree(), "ORD");
        assert_eq!(filtered.schemas.len(), 1);
        assert_eq!(filtered.schemas[0].name, "public");
        assert_eq!(filtered.schemas[0].tables.len(), 1);
        assert_eq!(filtered.schemas[0].tables[0].name, "orders");
    }

    #[test]
    fn filter_tree_matches_by_column_name() {
        let filtered = filter_tree(&sample_tree(), "email");
        assert_eq!(filtered.schemas.len(), 1);
        assert_eq!(filtered.schemas[0].tables.len(), 1);
        assert_eq!(filtered.schemas[0].tables[0].name, "customers");
    }

    #[test]
    fn filter_tree_drops_schemas_with_no_matching_tables() {
        let filtered = filter_tree(&sample_tree(), "summary");
        assert_eq!(filtered.schemas.len(), 1);
        assert_eq!(filtered.schemas[0].name, "reporting");
    }

    #[test]
    fn filter_tree_with_no_match_returns_an_empty_tree() {
        let filtered = filter_tree(&sample_tree(), "nonexistent");
        assert!(filtered.schemas.is_empty());
        assert!(tree_is_empty(&filtered));
    }
}
