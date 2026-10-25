//! The SQL / Agent switch at the composer's left.

use dioxus::prelude::*;

use super::state::{Composer, InputMode};
use crate::components::{HexagonMark, IconCodeBrackets};

const fn expanded_button_class(active: bool) -> &'static str {
    if active {
        "flex h-6 w-6 items-center justify-center rounded-[6px] border border-accent-border bg-accent text-bg transition"
    } else {
        "flex h-6 w-6 items-center justify-center rounded-[6px] border border-border bg-surface text-fg-faint transition"
    }
}

const fn compact_button_class(active: bool) -> &'static str {
    if active {
        "flex h-[22px] w-[22px] items-center justify-center rounded-full bg-accent text-bg transition"
    } else {
        "flex h-[22px] w-[22px] items-center justify-center rounded-full text-fg-faint transition hover:bg-fg/5"
    }
}

/// `compact` is the minimized pill's version.
#[component]
pub fn ModeToggle(composer: Composer, compact: bool) -> Element {
    let mut mode = composer.mode;
    let button_class = |active| {
        if compact {
            compact_button_class(active)
        } else {
            expanded_button_class(active)
        }
    };
    rsx! {
        div {
            class: if compact { "flex items-center gap-1" } else { "flex items-center gap-2" },
            button {
                r#type: "button",
                aria_label: "SQL mode",
                class: button_class(mode() == InputMode::Sql),
                onclick: move |_| mode.set(InputMode::Sql),
                IconCodeBrackets { class: "h-3.5 w-3.5" }
            }
            button {
                r#type: "button",
                aria_label: "Agent mode",
                class: button_class(mode() == InputMode::Agent),
                onclick: move |_| mode.set(InputMode::Agent),
                HexagonMark { class: "h-3.5 w-3.5" }
            }
        }
    }
}
