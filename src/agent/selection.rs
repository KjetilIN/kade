//! The slice of the schema a diagram selection sends along with a message
//! (#212): the selected tables' columns and the keys between them.

use std::collections::HashSet;
use std::fmt::Write as _;

use crate::agent::message::SelectionContext;
use crate::db::schema::SchemaSnapshot;
use crate::db::schema_graph::{column_list, relations, table_key, tables_of};

/// `keys` (`schema.table`) as a context block, in snapshot order. Keys that
/// aren't in the snapshot are left out.
pub fn selection_context(snapshot: &SchemaSnapshot, keys: &[String]) -> SelectionContext {
    let wanted: HashSet<&String> = keys.iter().collect();
    let mut tables = Vec::new();
    let mut text = String::from("Tables the user selected on the schema diagram:");
    for (schema, table) in tables_of(snapshot) {
        let key = table_key(schema, &table.name);
        if !wanted.contains(&key) {
            continue;
        }
        let rows = table
            .approx_row_count
            .map_or_else(String::new, |count| format!(" (~{count} rows)"));
        let _ = write!(text, "\n{key}{rows}");
        for column in &table.columns {
            let pk = if column.is_primary_key {
                " PRIMARY KEY"
            } else {
                ""
            };
            let _ = write!(text, "\n  {} {}{pk}", column.name, column.data_type);
        }
        tables.push(key);
    }
    let selected: HashSet<&String> = tables.iter().collect();
    let between: Vec<String> = relations(snapshot)
        .into_iter()
        .filter(|rel| selected.contains(&rel.from) && selected.contains(&rel.to))
        .map(|rel| {
            format!(
                "  {}{} → {}{}",
                rel.from,
                column_list(&rel.key.columns),
                rel.to,
                column_list(&rel.key.ref_columns)
            )
        })
        .collect();
    if between.is_empty() {
        text.push_str("\nNo foreign keys connect these tables directly.");
    } else {
        let _ = write!(text, "\nForeign keys between them:\n{}", between.join("\n"));
    }
    SelectionContext { tables, text }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema_graph::test_support::shop;

    #[test]
    fn the_slice_has_the_selected_tables_and_only_the_keys_between_them() {
        let context = selection_context(
            &shop(),
            &[
                "public.orders".to_string(),
                "public.customers".to_string(),
                "public.nope".to_string(),
            ],
        );
        assert_eq!(context.tables, ["public.customers", "public.orders"]);
        assert!(context
            .text
            .contains("public.orders (~10 rows)\n  id bigint PRIMARY KEY"));
        assert!(context.text.contains(
            "Foreign keys between them:\n  public.orders(customer_id) → public.customers(id)"
        ));
        assert!(!context.text.contains("addresses"));
    }

    #[test]
    fn unrelated_tables_say_so() {
        let context = selection_context(&shop(), &["public.tags".to_string()]);
        assert!(context
            .text
            .ends_with("No foreign keys connect these tables directly."));
    }
}
