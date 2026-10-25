//! The agent's latest join path (#213), shown above the diagram with its
//! SQL.

use dioxus::prelude::*;

use super::style::TOOL_BUTTON;
use crate::components::js::copy_to_clipboard;
use crate::contexts::toast::use_toast;
use crate::db::schema::{display_table_name, JoinPath};
use crate::session::diagram::use_diagram;

#[component]
pub fn JoinPathBar(path: JoinPath) -> Element {
    let mut join_path = use_diagram().join_path;
    let toast = use_toast();
    let sql = path.sql.clone();
    let route = path
        .tables
        .iter()
        .map(|t| display_table_name(t))
        .collect::<Vec<_>>()
        .join(" → ");

    rsx! {
        div {
            id: "schema-diagram-join-path",
            class: "flex flex-shrink-0 items-start gap-3 border-b border-border bg-surface px-3 py-2 text-xs",
            div { class: "min-w-0 flex-1",
                p { class: "text-fg",
                    span { class: "mr-2 font-medium text-success", "Join path" }
                    "{route}"
                }
                pre { class: "mt-1 overflow-x-auto font-mono text-[11px] text-fg-muted",
                    "{path.sql}"
                }
            }
            button {
                r#type: "button",
                class: TOOL_BUTTON,
                aria_label: "Copy join SQL",
                onclick: move |_| copy_to_clipboard(sql.clone(), toast),
                "Copy"
            }
            button {
                r#type: "button",
                class: TOOL_BUTTON,
                aria_label: "Dismiss join path",
                onclick: move |_| join_path.set(None),
                "Dismiss"
            }
        }
    }
}
