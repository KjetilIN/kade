use crate::components::{use_dialog, DialogKind};
use dioxus::desktop::{use_global_shortcut, HotKeyState};
use dioxus::prelude::*;

#[component]
pub fn ProjectOptions() -> Element {
    let mut dialog = use_dialog();

    let _ = use_global_shortcut("CmdOrCtrl+N", move |state| {
        if state == HotKeyState::Pressed {
            dialog.0.set(DialogKind::NewProject);
        }
    });

    rsx! {
        div { class: "flex flex-col items-center gap-2",
            button {
                class: "flex items-center gap-2 border-none cursor-pointer",
                onclick: move |_| dialog.0.set(DialogKind::NewProject),
                span { class: "text-xs px-1.5 py-0.5 border border-foreground/30 rounded font-mono", "⌘ + N" }
                span { "New Project" }
            }
        }
    }
}
