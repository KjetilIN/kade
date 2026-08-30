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

    let _ = use_global_shortcut("CmdOrCtrl+O", move |state| {
        if state == HotKeyState::Pressed {
            dialog.0.set(DialogKind::OpenProject);
        }
    });

    rsx! {
        div { class: "flex flex-col items-center gap-1.5",
            button {
                class: "inline-flex min-w-44 items-center justify-between gap-6 border-none px-3 py-2 text-xs text-foreground/80 transition hover:bg-foreground/5 hover:text-foreground",
                onclick: move |_| dialog.0.set(DialogKind::OpenProject),
                span { "Open Project" }
                span { class: "text-[0.6875rem] opacity-60 max-sm:hidden", "⌘ + O" }
            }
            button {
                class: "inline-flex min-w-44 items-center justify-between gap-6 border-none px-3 py-2 text-xs text-foreground/55 transition hover:bg-foreground/5 hover:text-foreground",
                onclick: move |_| dialog.0.set(DialogKind::NewProject),
                span { "New Project" }
                span { class: "text-[0.6875rem] opacity-60 max-sm:hidden", "⌘ + N" }
            }
        }
    }
}
