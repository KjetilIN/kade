//! The tools that describe the schema: `read_schema`, `read_table_columns`
//! and `find_join_path`.

use std::fmt::Write as _;

use super::output::{ToolOutput, UiAction};
use crate::db::schema::{SchemaSnapshot, TableInfo};
use crate::db::schema_graph::{
    column_list, describe_hop, incoming, join_paths, relations, resolve_table_key, resolve_tables,
    table_key, tables_of, to_join_path, Relation,
};
use crate::state::notes::{agent_context, Note};

/// `read_schema`: every table with its approximate row count, and with
/// `with_relations` the tables it references.
pub fn schema_listing(snapshot: &SchemaSnapshot, with_relations: bool) -> String {
    let mut text = String::new();
    for (schema, table) in tables_of(snapshot) {
        let rows = table
            .approx_row_count
            .map_or_else(String::new, |count| format!(" (~{count} rows)"));
        let _ = write!(text, "{schema}.{}{rows}", table.name);
        if with_relations {
            let targets = referenced_tables(schema, table);
            if !targets.is_empty() {
                let _ = write!(text, " → {}", targets.join(", "));
            }
        }
        text.push('\n');
    }
    if text.is_empty() {
        text.push_str("The connected role can't see any tables.");
    }
    text
}

/// The tables `table`'s foreign keys point at, each once, in key order.
fn referenced_tables(schema: &str, table: &TableInfo) -> Vec<String> {
    let mut targets: Vec<String> = Vec::new();
    for key in &table.foreign_keys {
        let target = short_key(schema, &table_key(&key.ref_schema, &key.ref_table));
        if !targets.contains(&target) {
            targets.push(target);
        }
    }
    targets
}

/// `key` without its schema when that's the same as `schema`, to keep
/// listings of large schemas short.
fn short_key(schema: &str, key: &str) -> String {
    key.strip_prefix(&format!("{schema}."))
        .unwrap_or(key)
        .to_string()
}

/// `read_table_columns`: every table named `wanted`, described.
pub fn table_columns(snapshot: &SchemaSnapshot, wanted: &str, notes: &[Note]) -> ToolOutput {
    let matches = resolve_tables(snapshot, wanted);
    if matches.is_empty() {
        return ToolOutput::error(format!(
            "There's no table named `{wanted}`. Run read_schema to see what's available."
        ));
    }
    let relations = relations(snapshot);
    let keys: Vec<String> = matches
        .iter()
        .map(|(schema, table)| table_key(schema, &table.name))
        .collect();
    let mut text = matches
        .into_iter()
        .zip(&keys)
        .map(|((schema, table), key)| describe_table(schema, table, &incoming(&relations, key)))
        .collect::<Vec<_>>()
        .join("\n");
    text.push_str(&agent_context(notes, &keys));
    ToolOutput::ok(text, false)
}

/// Columns, primary key, the keys this table declares and the keys that
/// point at it. Composite keys stay one line each.
fn describe_table(schema: &str, table: &TableInfo, referenced_by: &[&Relation<'_>]) -> String {
    let mut text = format!("{schema}.{}", table.name);
    if let Some(count) = table.approx_row_count {
        let _ = write!(text, " (~{count} rows)");
    }
    for column in &table.columns {
        let key = if column.is_primary_key {
            " PRIMARY KEY"
        } else {
            ""
        };
        let _ = write!(text, "\n  {} {}{key}", column.name, column.data_type);
    }
    if !table.foreign_keys.is_empty() {
        text.push_str("\n  references:");
        for key in &table.foreign_keys {
            let _ = write!(
                text,
                "\n    {} → {}.{}{}",
                column_list(&key.columns),
                key.ref_schema,
                key.ref_table,
                column_list(&key.ref_columns)
            );
        }
    }
    if !referenced_by.is_empty() {
        text.push_str("\n  referenced by:");
        for rel in referenced_by {
            let _ = write!(
                text,
                "\n    {}{} → {}",
                rel.from,
                column_list(&rel.key.columns),
                column_list(&rel.key.ref_columns)
            );
        }
    }
    text
}

/// `find_join_path`: the shortest paths and the first one's SQL.
pub fn find_join_path(
    snapshot: &SchemaSnapshot,
    from: &str,
    to: &str,
    notes: &[Note],
) -> ToolOutput {
    let (from_key, to_key) = match (
        resolve_table_key(snapshot, from),
        resolve_table_key(snapshot, to),
    ) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(error), _) | (_, Err(error)) => return ToolOutput::error(error),
    };
    if from_key == to_key {
        return ToolOutput::error("`from` and `to` are the same table; there's nothing to join.");
    }
    let paths = join_paths(snapshot, &from_key, &to_key);
    let Some(best) = paths.first() else {
        return ToolOutput::ok(
            format!("No foreign-key path connects {from_key} and {to_key}; join on columns you've checked by hand, if at all."),
            false,
        );
    };
    let mut text = format!("Shortest path ({} hops):\n", best.len());
    for hop in best {
        let _ = writeln!(text, "  {}", describe_hop(hop));
    }
    let path = to_join_path(best);
    let _ = write!(text, "SQL:\n{}", path.sql);
    for (index, alternative) in paths.iter().enumerate().skip(1) {
        let _ = write!(text, "\nAlternative {index}:");
        for hop in alternative {
            let _ = write!(text, "\n  {}", describe_hop(hop));
        }
    }
    text.push_str(&agent_context(notes, &path.tables));
    ToolOutput::ok(text, false).with_ui(UiAction::ShowJoinPath(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::{ColumnInfo, ForeignKeyInfo, SchemaInfo};
    use crate::db::schema_graph::test_support::{shop, snapshot, table};
    use crate::state::notes::NoteAuthor;

    fn note(target: &str, text: &str) -> Note {
        Note {
            target: target.to_string(),
            text: text.to_string(),
            author: NoteAuthor::User,
            created_at: 0,
        }
    }

    #[test]
    fn describe_table_lists_columns_types_and_primary_key() {
        let table = TableInfo {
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
            approx_row_count: Some(42),
            foreign_keys: Vec::new(),
        };
        assert_eq!(
            describe_table("public", &table, &[]),
            "public.users (~42 rows)\n  id integer PRIMARY KEY\n  email text"
        );
    }

    #[test]
    fn describe_table_omits_an_unknown_row_count() {
        let table = TableInfo {
            name: "empty".to_string(),
            columns: Vec::new(),
            approx_row_count: None,
            foreign_keys: Vec::new(),
        };
        assert_eq!(describe_table("app", &table, &[]), "app.empty");
    }

    #[test]
    fn table_columns_list_outgoing_and_incoming_keys() {
        let output = table_columns(&shop(), "orders", &[]);
        assert!(!output.is_error);
        assert!(output.content.contains(
            "  references:\n    (customer_id) → public.customers(id)\n    (billing_address_id) → public.addresses(id)"
        ));
        assert!(output
            .content
            .contains("  referenced by:\n    public.order_items(order_id) → (id)"));
        assert!(table_columns(&shop(), "nope", &[]).is_error);
    }

    #[test]
    fn composite_and_cross_schema_keys_are_one_line_each() {
        let mut line = table("line", &["id", "a", "b"], &[]);
        line.foreign_keys.push(ForeignKeyInfo {
            name: "line_parent_fkey".to_string(),
            columns: vec!["a".to_string(), "b".to_string()],
            ref_schema: "sales".to_string(),
            ref_table: "parent".to_string(),
            ref_columns: vec!["x".to_string(), "y".to_string()],
        });
        let mut snap = snapshot(vec![line]);
        snap.schemas.push(SchemaInfo {
            name: "sales".to_string(),
            tables: vec![table("parent", &["x", "y"], &[])],
        });
        let child = table_columns(&snap, "line", &[]).content;
        assert!(child.ends_with("  references:\n    (a, b) → sales.parent(x, y)"));
        let parent = table_columns(&snap, "sales.parent", &[]).content;
        assert!(parent.ends_with("  referenced by:\n    public.line(a, b) → (x, y)"));
        // Another schema's tables keep their schema in a relations listing.
        assert!(schema_listing(&snap, true).contains(" → sales.parent\n"));
    }

    #[test]
    fn keys_to_hidden_tables_are_still_listed() {
        let snap = snapshot(vec![table(
            "orders",
            &["id", "user_id"],
            &[("user_id", "secret_users")],
        )]);
        let output = table_columns(&snap, "orders", &[]).content;
        assert!(output.contains("(user_id) → public.secret_users(id)"));
    }

    #[test]
    fn read_schema_marks_relations_compactly_when_asked() {
        let plain = schema_listing(&shop(), false);
        assert!(plain.contains("public.orders (~10 rows)\n"));
        assert!(!plain.contains('→'));
        let related = schema_listing(&shop(), true);
        assert!(related.contains("public.orders (~10 rows) → customers, addresses\n"));
        assert!(related.contains("public.customers (~10 rows)\n"));
    }

    #[test]
    fn read_schema_lists_each_referenced_table_once() {
        // Two keys to `a` with one to `b` between them: a plain `dedup`
        // would only drop adjacent repeats.
        let snap = snapshot(vec![table(
            "t",
            &["id", "x", "y", "z"],
            &[("x", "a"), ("y", "b"), ("z", "a")],
        )]);
        assert!(schema_listing(&snap, true).contains(" → a, b\n"));
    }

    #[test]
    fn an_empty_schema_says_so() {
        assert_eq!(
            schema_listing(&snapshot(vec![]), false),
            "The connected role can't see any tables."
        );
    }

    #[test]
    fn short_keys_drop_only_the_same_schema() {
        assert_eq!(short_key("public", "public.orders"), "orders");
        assert_eq!(short_key("public", "sales.orders"), "sales.orders");
        assert_eq!(short_key("pub", "public.orders"), "public.orders");
    }

    #[test]
    fn table_columns_include_notes_on_that_table_only() {
        let notes = [
            note("public.orders.total", "in cents"),
            note("public.tags", "unused"),
        ];
        let output = table_columns(&shop(), "orders", &notes).content;
        assert!(output.contains("public.orders.total: in cents"));
        assert!(!output.contains("unused"));
    }

    #[test]
    fn find_join_path_returns_the_path_sql_and_alternatives() {
        let output = find_join_path(&shop(), "order_items", "customers", &[]);
        assert!(output.content.starts_with("Shortest path (2 hops):"));
        assert!(output
            .content
            .contains("JOIN customers t2 ON t2.id = t1.customer_id"));
        let Some(UiAction::ShowJoinPath(path)) = output.ui else {
            panic!("expected a join path action");
        };
        assert_eq!(
            path.tables,
            ["public.order_items", "public.orders", "public.customers"]
        );

        let tie = find_join_path(&shop(), "orders", "addresses", &[]);
        assert!(tie.content.contains("Alternative 1:"));
    }

    #[test]
    fn find_join_path_explains_missing_and_identical_tables() {
        assert!(find_join_path(&shop(), "orders", "nope", &[]).is_error);
        assert!(find_join_path(&shop(), "orders", "public.orders", &[]).is_error);
        let none = find_join_path(&shop(), "orders", "tags", &[]);
        assert!(!none.is_error);
        assert!(none.content.starts_with("No foreign-key path"));
        assert_eq!(none.ui, None);
    }
}
