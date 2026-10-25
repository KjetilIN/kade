//! "Displaying a-b of n rows", with previous/next page buttons when there
//! is more than one page.

use dioxus::prelude::*;

use super::TableControls;

const PAGE_BUTTON_CLASS: &str = "rounded-[6px] border border-border px-2 py-1 hover:bg-bg disabled:cursor-not-allowed disabled:opacity-50";

pub fn render_pagination(
    row_count: usize,
    (start, end): (usize, usize),
    page: usize,
    page_count: usize,
    controls: &TableControls,
) -> Element {
    let TableControls {
        page: mut page_signal,
        mut scroll_offset,
        ..
    } = *controls;
    let mut go_to = move |target: usize| {
        scroll_offset.set(0.0);
        page_signal.set(target);
    };

    rsx! {
        div { class: "flex items-center justify-between gap-3 pt-2 text-xs text-fg-muted",
            span { "Displaying {start + 1}-{end} of {row_count} rows" }
            if page_count > 1 {
                div { class: "flex items-center gap-2",
                    button {
                        r#type: "button",
                        class: PAGE_BUTTON_CLASS,
                        disabled: page == 0,
                        aria_label: "Previous results page",
                        onclick: move |_| go_to(page.saturating_sub(1)),
                        "Previous"
                    }
                    span { "Page {page + 1} of {page_count}" }
                    button {
                        r#type: "button",
                        class: PAGE_BUTTON_CLASS,
                        disabled: page + 1 == page_count,
                        aria_label: "Next results page",
                        onclick: move |_| go_to(page + 1),
                        "Next"
                    }
                }
            }
        }
    }
}
