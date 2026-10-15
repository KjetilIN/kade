use crate::components::{use_dialog, DialogKind, IconFolder, IconPlus};
use crate::state::{HotkeyBindings, HotkeyCommand, SettingsState};
use dioxus::prelude::*;

#[component]
pub fn ProjectOptions() -> Element {
    let mut dialog = use_dialog();
    let settings = use_context::<Signal<SettingsState>>();
    let hotkeys = settings.read().hotkeys.clone();
    let new_project_shortcut = HotkeyBindings::display_binding(
        hotkeys.binding(HotkeyCommand::NewProject),
        cfg!(target_os = "macos"),
    );
    let open_project_shortcut = HotkeyBindings::display_binding(
        hotkeys.binding(HotkeyCommand::OpenProject),
        cfg!(target_os = "macos"),
    );

    rsx! {
        div { class: "flex w-[480px] flex-col gap-0.5 rounded-[10px] border border-border bg-surface p-1.5",
            button {
                class: "flex items-center justify-between gap-6 rounded-[6px] border-none px-3 py-2.5 font-sans text-[14px] text-fg transition hover:bg-fg/5",
                onclick: move |_| dialog.0.set(DialogKind::NewProject),
                span { class: "flex items-center gap-3",
                    IconPlus { class: "h-[18px] w-[18px] text-fg-muted" }
                    span { "New project" }
                }
                span { class: "rounded-[4px] border border-border bg-bg px-1.5 py-0.5 font-mono text-[11px] text-fg-faint", "{new_project_shortcut}" }
            }
            button {
                class: "flex items-center justify-between gap-6 rounded-[6px] border-none px-3 py-2.5 font-sans text-[14px] text-fg transition hover:bg-fg/5",
                onclick: move |_| dialog.0.set(DialogKind::OpenProject),
                span { class: "flex items-center gap-3",
                    IconFolder { class: "h-[18px] w-[18px] text-fg-muted" }
                    span { "Open project" }
                }
                span { class: "rounded-[4px] border border-border bg-bg px-1.5 py-0.5 font-mono text-[11px] text-fg-faint", "{open_project_shortcut}" }
            }
        }
    }
}
