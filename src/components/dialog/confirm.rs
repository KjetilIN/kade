//! A confirmation before something that can't be undone: a message, then
//! Cancel and a red confirm button.

use dioxus::prelude::*;

use super::Dialog;
use crate::components::Backdrop;

#[component]
pub fn ConfirmDialog(
    title: String,
    /// The confirm button's element id.
    confirm_id: &'static str,
    confirm_label: &'static str,
    on_confirm: EventHandler<()>,
    on_cancel: EventHandler<()>,
    children: Element,
) -> Element {
    rsx! {
        Backdrop { on_close: on_cancel,
            Dialog {
                title,
                on_close: move |()| on_cancel.call(()),

                div { class: "flex max-w-96 flex-col gap-4",
                    {children}
                    div { class: "flex justify-end gap-2",
                        button {
                            class: "rounded-[6px] border border-border px-3 py-1.5 text-sm text-fg transition hover:bg-bg",
                            onclick: move |_| on_cancel.call(()),
                            "Cancel"
                        }
                        button {
                            id: confirm_id,
                            class: "rounded-[6px] border border-error-border bg-error/10 px-3 py-1.5 text-sm text-error transition hover:bg-error/20",
                            onclick: move |_| on_confirm.call(()),
                            "{confirm_label}"
                        }
                    }
                }
            }
        }
    }
}
