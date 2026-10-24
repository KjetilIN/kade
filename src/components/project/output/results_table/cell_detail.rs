//! The modal showing a cut-short cell's full value.

use dioxus::prelude::*;

use super::window::format_detail_value;

pub fn render_cell_detail(mut selected_cell: Signal<Option<String>>) -> Element {
    let Some(value) = selected_cell() else {
        return rsx! {};
    };
    let detail = format_detail_value(&value);

    rsx! {
        div {
            class: "fixed inset-0 z-50 flex items-center justify-center bg-backdrop/72 p-4",
            onclick: move |_| selected_cell.set(None),
            div {
                class: "flex max-h-[90vh] w-[48rem] max-w-full flex-col gap-4 rounded-[12px] border border-border bg-surface p-5",
                onclick: move |event| event.stop_propagation(),
                div { class: "flex items-center justify-between",
                    h2 { class: "text-base font-semibold text-fg", "Cell value" }
                    button {
                        r#type: "button",
                        class: "rounded-[6px] border border-border px-3 py-1.5 text-sm text-fg hover:bg-bg",
                        aria_label: "Close cell value",
                        onclick: move |_| selected_cell.set(None),
                        "Close"
                    }
                }
                pre { class: "min-h-0 overflow-auto whitespace-pre-wrap break-words rounded-[6px] bg-bg p-3 font-mono text-xs text-fg",
                    "{detail}"
                }
            }
        }
    }
}
