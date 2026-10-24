//! Which tables and relations an agent tool call touched: the table
//! argument of the schema tools, or the tables named in the SQL of the query
//! tools, matched against the schema snapshot. Used to hand the agent the
//! notes on those tables (#218).

use std::collections::HashSet;

use serde_json::Value;

use crate::agent::tools::tool_types::ToolType;
use crate::db::schema::SchemaSnapshot;
use crate::db::schema_graph::{relations, resolve_tables, table_key};
use crate::sql::tables::referenced_tables;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Touched {
    /// `schema.table` keys, in the order the call mentioned them.
    pub tables: Vec<String>,
    /// `(referencing table, key name)` of every foreign key between two
    /// touched tables.
    pub edges: Vec<(String, String)>,
}

/// The snapshot keys `name` refers to. A bare name in several schemas
/// prefers `public`, the default search path.
fn resolve(snapshot: &SchemaSnapshot, name: &str) -> Vec<String> {
    let matches: Vec<String> = resolve_tables(snapshot, name)
        .into_iter()
        .map(|(schema, table)| table_key(schema, &table.name))
        .collect();
    if matches.len() > 1 {
        if let Some(public) = matches.iter().find(|key| key.starts_with("public.")) {
            return vec![public.clone()];
        }
    }
    matches
}

fn strings<'a>(args: &'a Value, field: &str) -> impl Iterator<Item = &'a str> {
    args.get(field)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

/// The names a call to the tool `name` mentions, before matching.
fn mentioned(name: &str, args: &Value) -> Vec<String> {
    let text = |field: &str| args.get(field).and_then(Value::as_str).map(str::to_string);
    match ToolType::from_name(name) {
        Some(ToolType::ReadTableColumns | ToolType::ProposeNote | ToolType::ReadNotes) => {
            text("table").into_iter().collect()
        }
        Some(ToolType::SelectQuery | ToolType::ExecuteStatement) => text("sql")
            .map(|sql| referenced_tables(&sql))
            .unwrap_or_default(),
        Some(ToolType::FindJoinPath) => text("from").into_iter().chain(text("to")).collect(),
        Some(ToolType::ShowInDiagram) => strings(args, "tables").map(str::to_string).collect(),
        Some(ToolType::GroupDomains) => args
            .get("groups")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .flat_map(|group| strings(group, "tables"))
            .map(str::to_string)
            .collect(),
        Some(ToolType::ReadSchema | ToolType::ProfileSchema | ToolType::ReadGroups) | None => {
            Vec::new()
        }
    }
}

/// The tables and relations a call to the tool `name` with `args` touched.
pub fn touched_by(name: &str, args: &Value, snapshot: &SchemaSnapshot) -> Touched {
    let mut tables: Vec<String> = Vec::new();
    for key in mentioned(name, args)
        .iter()
        .flat_map(|name| resolve(snapshot, name))
    {
        if !tables.contains(&key) {
            tables.push(key);
        }
    }
    let set: HashSet<&String> = tables.iter().collect();
    let edges = relations(snapshot)
        .into_iter()
        .filter(|rel| set.contains(&rel.from) && set.contains(&rel.to))
        .map(|rel| (rel.from, rel.key.name.clone()))
        .collect();
    Touched { tables, edges }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::db::schema::SchemaInfo;
    use crate::db::schema_graph::test_support::{shop, table};

    #[test]
    fn schema_tools_touch_their_table_argument() {
        let touched = touched_by("read_table_columns", &json!({ "table": "ORDERS" }), &shop());
        assert_eq!(touched.tables, ["public.orders"]);
        assert!(touched.edges.is_empty());
        assert!(touched_by("read_schema", &json!({}), &shop())
            .tables
            .is_empty());
        let notes = touched_by("read_notes", &json!({ "table": "orders" }), &shop());
        assert_eq!(notes.tables, ["public.orders"]);
        assert!(touched_by("read_notes", &json!({}), &shop())
            .tables
            .is_empty());
        assert!(
            touched_by("read_groups", &json!({ "group": "Sales" }), &shop())
                .tables
                .is_empty()
        );
        assert!(
            touched_by("no_such_tool", &json!({ "table": "orders" }), &shop())
                .tables
                .is_empty()
        );
    }

    #[test]
    fn queries_touch_the_tables_in_their_sql_and_the_keys_between_them() {
        let touched = touched_by(
            "select_query",
            &json!({ "sql": "SELECT * FROM order_items i JOIN orders o ON o.id = i.order_id JOIN nope ON true" }),
            &shop(),
        );
        assert_eq!(touched.tables, ["public.order_items", "public.orders"]);
        assert_eq!(
            touched.edges,
            [(
                "public.order_items".to_string(),
                "order_items_order_id_fkey".to_string()
            )]
        );
    }

    #[test]
    fn diagram_tools_touch_every_table_they_name() {
        let shop = shop();
        let path = touched_by(
            "find_join_path",
            &json!({ "from": "orders", "to": "customers" }),
            &shop,
        );
        assert_eq!(path.tables, ["public.orders", "public.customers"]);
        let view = touched_by(
            "show_in_diagram",
            &json!({ "tables": ["products", "categories"], "caption": "x" }),
            &shop,
        );
        assert_eq!(view.tables, ["public.products", "public.categories"]);
        let groups = touched_by(
            "group_domains",
            &json!({ "groups": [{ "name": "a", "tables": ["tags"] }] }),
            &shop,
        );
        assert_eq!(groups.tables, ["public.tags"]);
    }

    #[test]
    fn a_bare_name_in_several_schemas_prefers_public() {
        let mut snap = shop();
        snap.schemas.push(SchemaInfo {
            name: "archive".to_string(),
            tables: vec![table("orders", &["id"], &[])],
        });
        let touched = touched_by(
            "select_query",
            &json!({ "sql": "SELECT 1 FROM orders" }),
            &snap,
        );
        assert_eq!(touched.tables, ["public.orders"]);
        let qualified = touched_by(
            "select_query",
            &json!({ "sql": "SELECT 1 FROM archive.orders" }),
            &snap,
        );
        assert_eq!(qualified.tables, ["archive.orders"]);
    }
}
