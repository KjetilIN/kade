use dioxus::prelude::*;

use crate::components::dialog::ConfirmDialog;

/// Confirmation step before running a submission that contains one or more
/// DELETE/UPDATE statements with no WHERE clause (#90) — each would affect
/// every row in its table.
#[component]
pub fn ConfirmUnsafeQueryDialog(
    flagged: Vec<(usize, String)>,
    on_confirm: EventHandler<()>,
    on_cancel: EventHandler<()>,
) -> Element {
    let plural = if flagged.len() > 1 { "s" } else { "" };

    rsx! {
        ConfirmDialog {
            title: "Confirm Query".to_string(),
            confirm_id: "confirm-unsafe-query",
            confirm_label: "Run anyway",
            on_confirm,
            on_cancel,
            p { class: "text-sm text-fg-muted",
                "This has no WHERE clause, so it will affect every row in the following table{plural}:"
            }
            ul { class: "flex flex-col gap-1 text-sm text-fg",
                for (index , table) in flagged.iter().cloned() {
                    li {
                        "Statement {index}: "
                        span { class: "font-medium", "{table}" }
                    }
                }
            }
        }
    }
}
