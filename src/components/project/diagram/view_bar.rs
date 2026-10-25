//! The bar shown while the diagram is narrowed to a view (#214): its name
//! and caption, and saving, deleting or leaving it.

use dioxus::prelude::*;

use super::style::TOOL_BUTTON;
use crate::contexts::toast::use_toast;
use crate::session::diagram::{use_diagram, ActiveView, DiagramSession};

#[component]
pub fn ViewBar(
    active: ActiveView,
    /// The name typed for saving the view; kept by the diagram so it
    /// survives leaving the view.
    view_name: Signal<String>,
) -> Element {
    let session = use_diagram();
    let DiagramSession {
        mut layout,
        mut view,
        mut fit_requested,
        ..
    } = session;
    let mut view_name = view_name;
    let mut toast = use_toast();

    rsx! {
        div {
            id: "schema-diagram-view",
            class: "flex flex-shrink-0 flex-wrap items-center gap-2 border-b border-border bg-surface px-3 py-2 text-xs",
            span { class: "font-medium text-fg",
                if let Some(name) = active.saved_as.as_ref() {
                    "{name}"
                } else {
                    "View"
                }
            }
            if !active.caption.is_empty() {
                span { id: "schema-diagram-caption", class: "text-fg-muted", "{active.caption}" }
            }
            span { class: "text-fg-faint", "{active.tables.len()} tables" }
            div { class: "flex-1" }
            if let Some(name) = active.saved_as {
                button {
                    r#type: "button",
                    class: TOOL_BUTTON,
                    aria_label: "Delete view",
                    onclick: move |_| {
                        layout.with_mut(|layout| layout.delete_view(&name));
                        view.set(None);
                        fit_requested.set(true);
                        session.save_layout_or_warn(toast);
                    },
                    "Delete view"
                }
            } else {
                input {
                    id: "schema-diagram-view-name",
                    r#type: "text",
                    placeholder: "View name",
                    class: "h-7 w-40 rounded-[6px] border border-border bg-bg px-2 text-xs text-fg outline-none placeholder:text-fg-faint",
                    value: "{view_name}",
                    oninput: move |event| view_name.set(event.value()),
                }
                button {
                    r#type: "button",
                    class: TOOL_BUTTON,
                    aria_label: "Save view",
                    onclick: move |_| {
                        match session.save_view(&view_name()) {
                            Ok(()) => view_name.set(String::new()),
                            Err(error) => toast.warning(error),
                        }
                    },
                    "Save view"
                }
            }
            button {
                r#type: "button",
                class: TOOL_BUTTON,
                aria_label: "Exit view",
                onclick: move |_| {
                    view.set(None);
                    fit_requested.set(true);
                },
                "Exit view"
            }
        }
    }
}
