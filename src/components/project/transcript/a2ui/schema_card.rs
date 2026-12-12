//! A table's structure from the project's schema: its columns, their
//! types and keys, with a button to open it on the diagram.

use dioxus::prelude::*;

use crate::components::format::format_row_estimate;
use crate::components::IconDiagram;
use crate::db::schema::{resolve_tables, table_key, TableInfo};
use crate::session::a2ui::ModuleHost;

#[component]
pub fn SchemaCard(table: String) -> Element {
    let host = use_context::<ModuleHost>();
    let schema = host.schema.read();
    let found =
        schema.as_ref().and_then(
            |snapshot| match resolve_tables(snapshot, &table).as_slice() {
                [(schema_name, info)] => {
                    Some((table_key(schema_name, &info.name), (*info).clone()))
                }
                _ => None,
            },
        );
    let Some((key, info)) = found else {
        return rsx! {
            p { class: "text-[11px] text-error-text", "There's no table named {table}." }
        };
    };
    let rows = column_rows(&info);
    let row_count = info
        .approx_row_count
        .filter(|count| *count >= 0)
        .map(format_row_estimate);
    let caption = info.name.clone();

    rsx! {
        div { class: "a2ui-schema-table flex flex-col overflow-hidden rounded-[6px] border border-border bg-bg",
            div { class: "flex items-center gap-2 border-b border-border px-3 py-1.5",
                span { class: "font-mono text-xs text-accent", "{key}" }
                if let Some(count) = row_count {
                    span { class: "font-mono text-[11px] text-fg-faint", "{count}" }
                }
                button {
                    r#type: "button",
                    class: "ml-auto flex flex-none items-center gap-1 rounded-[5px] px-1.5 py-0.5 text-[11px] text-fg-muted transition hover:bg-surface hover:text-fg",
                    onclick: move |_| host.show_tables.call((vec![key.clone()], caption.clone())),
                    IconDiagram { class: "h-3 w-3" }
                    "Show in diagram"
                }
            }
            ul { class: "flex flex-col py-1 font-mono text-xs",
                for (name, data_type, marker) in rows {
                    li { class: "flex items-baseline gap-2 px-3 py-0.5",
                        span { class: "w-6 flex-none text-[10px] text-accent", "{marker}" }
                        span { class: "min-w-0 flex-1 truncate text-fg", "{name}" }
                        span { class: "flex-none text-fg-faint", "{data_type}" }
                    }
                }
            }
        }
    }
}

/// Each column's name, type and key marker (`PK`, `FK`, both, or none).
fn column_rows(table: &TableInfo) -> Vec<(String, String, &'static str)> {
    table
        .columns
        .iter()
        .map(|column| {
            let foreign = table.is_foreign_key_column(&column.name);
            let marker = match (column.is_primary_key, foreign) {
                (true, true) => "PK FK",
                (true, false) => "PK",
                (false, true) => "FK",
                (false, false) => "",
            };
            (column.name.clone(), column.data_type.clone(), marker)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::test_support::shop;

    #[test]
    fn columns_are_marked_with_their_keys() {
        let shop = shop();
        let addresses = shop.table("public.addresses").cloned().unwrap_or_default();
        let rows = column_rows(&addresses);
        let marker = |name: &str| {
            rows.iter()
                .find(|(column, _, _)| column == name)
                .map(|(_, _, marker)| *marker)
        };
        assert_eq!(marker("customer_id"), Some("FK"));
        assert_eq!(rows.len(), addresses.columns.len());
    }
}
