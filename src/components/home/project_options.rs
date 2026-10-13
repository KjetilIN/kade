use crate::components::{modifier_label, use_dialog, DialogKind, IconFolder, IconPlus};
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

    let modifier = modifier_label(cfg!(target_os = "macos"));

    rsx! {
        div { class: "flex w-[480px] flex-col gap-0.5 rounded-[10px] border border-border bg-surface p-1.5",
            button {
                class: "flex items-center justify-between gap-6 rounded-[6px] border-none px-3 py-2.5 font-sans text-[14px] text-fg transition hover:bg-fg/5",
                onclick: move |_| dialog.0.set(DialogKind::NewProject),
                span { class: "flex items-center gap-3",
                    IconPlus { class: "h-[18px] w-[18px] text-fg-muted" }
                    span { "New project" }
                }
                span { class: "rounded-[4px] border border-border bg-bg px-1.5 py-0.5 font-mono text-[11px] text-fg-faint", "{modifier}N" }
            }
            button {
                class: "flex items-center justify-between gap-6 rounded-[6px] border-none px-3 py-2.5 font-sans text-[14px] text-fg transition hover:bg-fg/5",
                onclick: move |_| dialog.0.set(DialogKind::OpenProject),
                span { class: "flex items-center gap-3",
                    IconFolder { class: "h-[18px] w-[18px] text-fg-muted" }
                    span { "Open project" }
                }
                span { class: "rounded-[4px] border border-border bg-bg px-1.5 py-0.5 font-mono text-[11px] text-fg-faint", "{modifier}O" }
            }
        }
    }
}
