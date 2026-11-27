//! A module that couldn't be shown: what's wrong, and its JSON.

use dioxus::prelude::*;

use crate::components::IconWarningTriangle;

#[component]
pub fn ErrorCard(source: String, errors: Vec<String>) -> Element {
    rsx! {
        details { class: "a2ui-error rounded-[6px] border border-border bg-surface px-3 py-2 text-xs",
            summary { class: "flex cursor-pointer list-none items-center gap-2 text-fg-muted",
                IconWarningTriangle { class: "h-3.5 w-3.5 flex-none text-error-text" }
                "This module couldn't be shown"
            }
            ul { class: "mt-2 flex flex-col gap-1 text-error-text",
                for error in errors {
                    li { "{error}" }
                }
            }
            pre { class: "mt-2 max-h-48 overflow-auto whitespace-pre-wrap rounded border border-border bg-bg p-2 font-mono text-[11px] text-fg-muted",
                "{source}"
            }
        }
    }
}
