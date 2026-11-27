//! The shortest foreign-key path between two tables, as a chain of tables
//! with the keys between them.

use dioxus::prelude::*;

use crate::agent::a2ui::join_view;
use crate::components::IconDiagram;
use crate::contexts::a2ui::ModuleHost;
use crate::db::schema::display_table_name;

#[component]
pub fn JoinPathView(from: String, to: String) -> Element {
    let host = use_context::<ModuleHost>();
    let schema = host.schema.read();
    let view = schema
        .as_ref()
        .ok_or_else(|| "The schema hasn't loaded yet.".to_string())
        .and_then(|snapshot| join_view(snapshot, &from, &to));
    let view = match view {
        Ok(view) => view,
        Err(error) => {
            return rsx! {
                p { class: "text-[11px] text-error-text", "{error}" }
            };
        }
    };
    let path = view.path.clone();
    rsx! {
        div { class: "a2ui-join-path flex flex-col gap-2 rounded-[6px] border border-border bg-bg p-3 text-xs",
            div { class: "flex flex-wrap items-center gap-1.5",
                for (index, table) in view.tables.iter().enumerate() {
                    span { key: "{index}", class: "contents",
                        if index > 0 {
                            span { class: "text-fg-faint", "→" }
                        }
                        span { class: "rounded border border-accent-border px-1.5 py-0.5 font-mono text-accent",
                            "{display_table_name(table)}"
                        }
                    }
                }
                button {
                    r#type: "button",
                    class: "ml-auto flex flex-none items-center gap-1 rounded-[5px] px-1.5 py-0.5 text-[11px] text-fg-muted transition hover:bg-surface hover:text-fg",
                    onclick: move |_| host.show_join_path.call(path.clone()),
                    IconDiagram { class: "h-3 w-3" }
                    "Show in diagram"
                }
            }
            ul { class: "flex flex-col gap-0.5 font-mono text-[11px] text-fg-muted",
                for (index, hop) in view.hops.into_iter().enumerate() {
                    li { key: "{index}", "{hop}" }
                }
            }
        }
    }
}
