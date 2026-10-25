//! The rows of the schema browser's tree.

use std::collections::HashSet;

use dioxus::prelude::*;

use super::tree::{ColumnNode, SchemaNode, TableNode};
use crate::components::format::format_row_estimate;
use crate::components::IconChevron;
use crate::db::schema::table_key;
use crate::sql::ident::{qualified_table_identifier, quote_identifier};

/// Takes `key` out of `set`, or puts it in when it isn't there.
fn toggle_in(set: &mut HashSet<String>, key: &str) {
    if !set.remove(key) {
        set.insert(key.to_string());
    }
}

/// The accessible label of a row's expand/collapse button.
fn toggle_label(expanded: bool, kind: &str, name: &str) -> String {
    if expanded {
        format!("Collapse {kind} {name}")
    } else {
        format!("Expand {kind} {name}")
    }
}

/// A schema's row, and its tables while it's expanded.
#[component]
pub fn SchemaNodeView(
    schema: SchemaNode,
    collapsed: Signal<HashSet<String>>,
    expanded_tables: Signal<HashSet<String>>,
    /// Filtering shows every match expanded.
    force_expand: bool,
    on_insert: EventHandler<String>,
) -> Element {
    let mut collapsed = collapsed;
    let name = schema.name.clone();
    let expanded = force_expand || !collapsed().contains(&name);
    let toggle_label = toggle_label(expanded, "schema", &name);

    rsx! {
        div {
            "data-schema": "{schema.name}",
            button {
                r#type: "button",
                class: "flex w-full items-center gap-1 px-3 py-1 text-left text-xs text-fg hover:bg-fg/5",
                aria_expanded: expanded,
                aria_label: "{toggle_label}",
                onclick: move |_| collapsed.with_mut(|set| toggle_in(set, &name)),
                IconChevron { class: "h-3.5 w-3.5 flex-none text-fg-faint", open: expanded }
                span { class: "truncate font-medium", "{schema.name}" }
            }
            if expanded {
                for table in schema.tables {
                    TableNodeView {
                        key: "{table.name}",
                        schema_name: schema.name.clone(),
                        table,
                        expanded_tables,
                        force_expand,
                        on_insert,
                    }
                }
            }
        }
    }
}

/// A table's row, and its columns while it's expanded.
#[component]
fn TableNodeView(
    schema_name: String,
    table: TableNode,
    expanded_tables: Signal<HashSet<String>>,
    force_expand: bool,
    on_insert: EventHandler<String>,
) -> Element {
    let mut expanded_tables = expanded_tables;
    let key = table_key(&schema_name, &table.name);
    let expanded = force_expand || expanded_tables().contains(&key);
    let toggle_label = toggle_label(expanded, "table", &key);
    let qualified_name = qualified_table_identifier(&schema_name, &table.name);
    let insert_label = format!("Insert {qualified_name}");

    rsx! {
        div {
            "data-table": "{table.name}",
            div {
                class: "flex items-center gap-1 py-0.5 pl-6 pr-3 text-xs text-fg-muted hover:bg-fg/5",
                button {
                    r#type: "button",
                    class: "flex-none",
                    aria_expanded: expanded,
                    aria_label: "{toggle_label}",
                    onclick: move |_| expanded_tables.with_mut(|set| toggle_in(set, &key)),
                    IconChevron { class: "h-3 w-3 text-fg-faint", open: expanded }
                }
                button {
                    r#type: "button",
                    class: "min-w-0 flex-1 truncate text-left font-mono",
                    aria_label: "{insert_label}",
                    onclick: move |_| on_insert.call(qualified_name.clone()),
                    "{table.name}"
                }
                if let Some(count) = table.approx_row_count {
                    span {
                        class: "flex-none text-[10px] text-fg-faint",
                        "{format_row_estimate(count)}"
                    }
                }
            }
            if expanded {
                for column in table.columns.iter().cloned() {
                    ColumnNodeView { key: "{column.name}", column, on_insert }
                }
            }
        }
    }
}

/// A column's row: click its name to insert it.
#[component]
fn ColumnNodeView(column: ColumnNode, on_insert: EventHandler<String>) -> Element {
    let insert_label = format!("Insert {}", column.name);
    let identifier = quote_identifier(&column.name);

    rsx! {
        div {
            class: "flex items-center gap-2 py-0.5 pl-12 pr-3 font-mono text-[11px]",
            "data-column": "{column.name}",
            button {
                r#type: "button",
                class: "min-w-0 truncate text-left text-fg",
                aria_label: "{insert_label}",
                onclick: move |_| on_insert.call(identifier.clone()),
                "{column.name}"
            }
            span { class: "truncate text-fg-faint", "{column.data_type}" }
            if column.is_primary_key {
                span {
                    class: "flex-none rounded-[3px] border border-border px-1 text-[9px] uppercase tracking-wide text-fg-muted",
                    "PK"
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggling_adds_then_removes() {
        let mut set = HashSet::new();
        toggle_in(&mut set, "a");
        assert!(set.contains("a"));
        toggle_in(&mut set, "a");
        assert!(set.is_empty());
    }

    #[test]
    fn toggle_labels_say_what_a_click_does() {
        assert_eq!(
            toggle_label(true, "schema", "public"),
            "Collapse schema public"
        );
        assert_eq!(
            toggle_label(false, "table", "public.orders"),
            "Expand table public.orders"
        );
    }
}
