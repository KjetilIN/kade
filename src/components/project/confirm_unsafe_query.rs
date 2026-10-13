use dioxus::prelude::*;

use crate::components::dialog::Dialog;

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
        div {
            class: "fixed inset-0 z-50 flex items-center justify-center bg-backdrop/72",
            onclick: move |_| on_cancel.call(()),

            Dialog {
                title: "Confirm Query".to_string(),
                on_close: move |()| on_cancel.call(()),

                div { class: "flex max-w-96 flex-col gap-4",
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
                    div { class: "flex justify-end gap-2",
                        button {
                            class: "rounded-[6px] border border-border px-3 py-1.5 text-sm text-fg transition hover:bg-bg",
                            onclick: move |_| on_cancel.call(()),
                            "Cancel"
                        }
                        button {
                            id: "confirm-unsafe-query",
                            class: "rounded-[6px] border border-error-border bg-error/10 px-3 py-1.5 text-sm text-error transition hover:bg-error/20",
                            onclick: move |_| on_confirm.call(()),
                            "Run anyway"
                        }
                    }
                }
            }
        }
    }
}
