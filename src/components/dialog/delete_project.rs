use dioxus::prelude::*;

use super::ConfirmDialog;

/// Confirmation step before a project and its on-disk data are deleted.
#[component]
pub fn DeleteProjectDialog(
    project_name: String,
    on_confirm: EventHandler<()>,
    on_cancel: EventHandler<()>,
) -> Element {
    rsx! {
        ConfirmDialog {
            title: "Delete Project".to_string(),
            confirm_id: "confirm-delete-project",
            confirm_label: "Delete",
            on_confirm,
            on_cancel,
            p { class: "text-sm text-fg-muted",
                "Delete "
                span { class: "font-medium text-fg", "{project_name}" }
                "? This permanently removes the project and its saved data from disk. This cannot be undone."
            }
        }
    }
}
