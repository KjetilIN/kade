use dioxus::prelude::*;

use crate::components::dialog::{use_dialog, DialogKind};
use crate::components::use_toast;
use crate::components::{Button, ButtonVariant, IconButton, IconChevron, IconSearch, IconSliders};
use crate::state::SettingsState;

mod appearance;
mod editor;
mod general;
mod keymap;
mod tree;

use appearance::AppearancePage;
use editor::EditorPage;
use general::GeneralPage;
use keymap::KeymapPage;
use tree::{row_class, Page, TREE};

#[component]
pub fn SettingsDialog() -> Element {
    let mut dialog = use_dialog();
    let mut toast = use_toast();
    let mut saved = use_context::<Signal<SettingsState>>();

    // In-memory edits; only written to `saved` and disk on Save.
    let draft = use_signal(|| saved.read().clone());
    let font_text = use_signal(|| saved.read().font_size.to_string());
    let query_timeout_text = use_signal(|| saved.read().query_timeout_secs.to_string());
    let row_limit_text = use_signal(|| saved.read().default_row_limit.to_string());
    let editor_font_size_text = use_signal(|| saved.read().editor_font_size.to_string());
    let tab_width_text = use_signal(|| saved.read().tab_width.to_string());

    let mut selected = use_signal(|| Page::General);
    let mut providers_open = use_signal(|| true);
    let mut agent_open = use_signal(|| false);

    let page = selected();
    let has_hotkey_conflicts = !draft.read().hotkeys.conflicts().is_empty();

    rsx! {
        div {
            class: "flex h-[680px] max-h-[95vh] w-[1040px] max-w-[95vw] flex-col overflow-hidden rounded-[12px] border border-accent-border bg-surface font-sans text-fg",
            onclick: move |evt| evt.stop_propagation(),

            div { class: "flex flex-none items-center justify-between border-b border-border px-5 py-3.5",
                span { class: "font-display text-[16px] font-bold text-fg", "Settings" }
                IconButton {
                    aria_label: "Close settings".to_string(),
                    onclick: move |_| dialog.0.set(DialogKind::None),
                    "×"
                }
            }

            // Not wired up yet.
            div { class: "flex-none border-b border-border px-5 py-3",
                div { class: "flex items-center gap-2 rounded-[7px] border border-border bg-bg px-3 py-2",
                    IconSearch { class: "h-4 w-4 text-fg-faint" }
                    input {
                        class: "w-full border-none bg-transparent text-[13px] text-fg outline-none placeholder:text-fg-faint",
                        placeholder: "Search settings…",
                    }
                }
            }

            div { class: "flex min-h-0 flex-1",
                nav { class: "w-[230px] flex-none overflow-y-auto border-r border-border p-2.5",
                    for entry in TREE.iter() {
                        if let Some(leaf) = entry.page {
                            button {
                                key: "{entry.label}",
                                r#type: "button",
                                class: row_class(page == leaf),
                                onclick: move |_| selected.set(leaf),
                                IconSliders { class: "h-4 w-4 flex-none" }
                                span { "{entry.label}" }
                            }
                        } else {
                            {
                                let is_providers = entry.label == "Providers";
                                let open = if is_providers { providers_open() } else { agent_open() };
                                rsx! {
                                    button {
                                        key: "{entry.label}",
                                        r#type: "button",
                                        class: row_class(false),
                                        onclick: move |_| {
                                            if is_providers {
                                                providers_open.set(!providers_open());
                                            } else {
                                                agent_open.set(!agent_open());
                                            }
                                        },
                                        IconChevron { class: "h-4 w-4 flex-none transition", open }
                                        span { "{entry.label}" }
                                    }
                                    if open {
                                        for child in entry.children.iter().copied() {
                                            button {
                                                key: "{child.title()}",
                                                r#type: "button",
                                                class: "{row_class(page == child)} pl-[23px]",
                                                onclick: move |_| selected.set(child),
                                                if is_providers {
                                                    // Not-configured outline dot; verify/auth is a follow-up.
                                                    span { class: "h-2 w-2 flex-none rounded-full border border-fg-faint" }
                                                } else {
                                                    IconSliders { class: "h-4 w-4 flex-none" }
                                                }
                                                span { "{child.title()}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                div { class: "min-w-0 flex-1 overflow-y-auto p-8",
                    div { class: "mb-6 flex flex-col gap-1",
                        span { class: "font-mono text-[10px] tracking-[0.14em] text-fg-faint", "{page.eyebrow()}" }
                        h2 { class: "font-display text-[19px] font-bold text-fg", "{page.title()}" }
                    }

                    if page == Page::General {
                        GeneralPage { draft, font_text, query_timeout_text, row_limit_text }
                    } else if page == Page::Appearance {
                        AppearancePage { draft }
                    } else if page == Page::Editor {
                        EditorPage { draft, editor_font_size_text, tab_width_text }
                    } else if page == Page::Keymap {
                        KeymapPage { draft }
                    } else {
                        p { class: "text-[13px] text-fg-faint", "These settings are not available yet." }
                    }
                }
            }

            div { class: "flex flex-none items-center justify-end gap-2 border-t border-border px-5 py-3.5",
                if has_hotkey_conflicts {
                    span {
                        role: "alert",
                        class: "mr-auto text-xs text-error",
                        "Resolve shortcut conflicts before saving."
                    }
                }
                Button {
                    variant: ButtonVariant::Secondary,
                    button_type: "button".to_string(),
                    disabled: false,
                    onclick: move |_| dialog.0.set(DialogKind::None),
                    "Cancel"
                }
                Button {
                    variant: ButtonVariant::Primary,
                    button_type: "button".to_string(),
                    disabled: has_hotkey_conflicts,
                    onclick: move |_| {
                        let next = draft.read().clone();
                        if let Err(error) = next.save() {
                            toast.error(format!("Could not save settings: {error}"));
                            return;
                        }
                        saved.set(next);
                        dialog.0.set(DialogKind::None);
                    },
                    "Save"
                }
            }
        }
    }
}
