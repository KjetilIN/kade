use crate::db::schema::SchemaSnapshot;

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
}
