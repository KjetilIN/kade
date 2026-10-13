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
    use crate::db::schema::{SchemaInfo, TableInfo};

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
}
