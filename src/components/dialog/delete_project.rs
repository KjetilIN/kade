use dioxus::prelude::*;

use crate::components::dialog::Dialog;

/// Confirmation step before a project and its on-disk data are deleted.
#[component]
pub fn DeleteProjectDialog(
    project_name: String,
    on_confirm: EventHandler<()>,
    on_cancel: EventHandler<()>,
) -> Element {
    rsx! {
        div {
            class: "fixed inset-0 z-50 flex items-center justify-center bg-backdrop/72",
            onclick: move |_| on_cancel.call(()),

            Dialog {
                title: "Delete Project".to_string(),
                on_close: move |()| on_cancel.call(()),

                div { class: "flex max-w-96 flex-col gap-4",
                    p { class: "text-sm text-fg-muted",
                        "Delete "
                        span { class: "font-medium text-fg", "{project_name}" }
                        "? This permanently removes the project and its saved data from disk. This cannot be undone."
                    }
                    div { class: "flex justify-end gap-2",
                        button {
                            class: "rounded-[6px] border border-border px-3 py-1.5 text-sm text-fg transition hover:bg-bg",
                            onclick: move |_| on_cancel.call(()),
                            "Cancel"
                        }
                        button {
                            id: "confirm-delete-project",
                            class: "rounded-[6px] border border-error-border bg-error/10 px-3 py-1.5 text-sm text-error transition hover:bg-error/20",
                            onclick: move |_| on_confirm.call(()),
                            "Delete"
                        }
                    }
                }
            }
        }
    }
}
