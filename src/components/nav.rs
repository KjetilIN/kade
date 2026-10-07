use crate::components::HexagonMark;
use dioxus::prelude::*;

#[component]
pub fn Nav(
    project_name: String,
    connected: bool,
    database_name: String,
    on_delete: EventHandler<()>,
) -> Element {
    let connection_label = if connected {
        "Connected"
    } else {
        "Disconnected"
    };
    let pill_class = if connected {
        "inline-flex items-center gap-1.5 rounded-full border border-success-border bg-success/10 px-2.5 py-1 text-xs text-success"
    } else {
        "inline-flex items-center gap-1.5 rounded-full border border-border bg-steel/10 px-2.5 py-1 text-xs text-fg-muted"
    };
    let dot_class = if connected {
        "h-1.5 w-1.5 rounded-full bg-success"
    } else {
        "h-1.5 w-1.5 rounded-full bg-steel"
    };

    rsx! {
        nav {
            class: "flex h-11 flex-shrink-0 items-center gap-2 border-b border-border bg-surface px-3",
            HexagonMark { class: "h-4 w-4 text-accent" }
            span { class: "font-display text-sm font-medium text-fg", "kade" }
            span { class: "ml-2 text-sm font-medium text-fg", "{project_name}" }
            div { class: "flex-1" }
            div {
                class: "{pill_class}",
                aria_label: connection_label,
                title: connection_label,
                span { class: "{dot_class}" }
                if connected {
                    if database_name.is_empty() {
                        "Connected"
                    } else {
                        "Connected · {database_name}"
                    }
                } else {
                    "Disconnected"
                }
            }
            button {
                id: "delete-project",
                class: "rounded-[6px] border border-border px-2.5 py-1 text-xs text-fg-muted transition hover:border-error-border hover:text-error",
                onclick: move |_| on_delete.call(()),
                "Delete"
            }
        }
    }
}
