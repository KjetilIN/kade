//! A table card's note marker, in its top-right corner (#218).

use dioxus::prelude::*;

use super::icons::{ToolIcon, NOTE_ICON};

/// The count when the table has notes, or a faint "+" while the card is
/// hovered when it doesn't. `on_open` gets whether this is the first note
/// (focus the composer).
#[component]
pub fn NoteIndicator(table: String, count: usize, on_open: EventHandler<bool>) -> Element {
    let open = move |event: MouseEvent, first: bool| {
        event.stop_propagation();
        on_open.call(first);
    };
    rsx! {
        div {
            class: "group/note absolute -right-2 -top-2 z-10",
            onmousedown: move |event| event.stop_propagation(),
            if count > 0 {
                button {
                    r#type: "button",
                    class: "note-badge flex h-5 min-w-5 items-center justify-center gap-0.5 rounded-[5px] bg-accent px-1 font-mono text-[10px] font-medium text-bg shadow",
                    aria_label: "Notes on {table}",
                    onclick: move |event| open(event, false),
                    ToolIcon { path: NOTE_ICON, class: "h-3 w-3" }
                    "{count}"
                }
                span { class: "pointer-events-none absolute right-0 top-6 hidden whitespace-nowrap rounded-[4px] border border-border bg-surface px-1.5 py-0.5 font-mono text-[10px] text-fg-muted shadow group-hover/note:block",
                    if count == 1 {
                        "1 note · click to view"
                    } else {
                        "{count} notes · click to view"
                    }
                }
            } else {
                button {
                    r#type: "button",
                    class: "note-ghost hidden h-5 w-5 items-center justify-center rounded-[5px] border border-dashed border-fg-faint bg-surface text-xs text-fg-faint transition hover:text-fg group-hover/card:flex",
                    aria_label: "Add a note to {table}",
                    onclick: move |event| open(event, true),
                    "+"
                }
            }
        }
    }
}
