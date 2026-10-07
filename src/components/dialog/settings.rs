use dioxus::prelude::*;

use crate::components::dialog::host::{use_dialog, DialogKind};
use crate::components::use_toast;
use crate::state::{AccentColor, SettingsState, MAX_FONT_SIZE, MIN_FONT_SIZE};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    General,
    Appearance,
    ProviderAnthropic,
    ProviderOpenAi,
    ProviderLocal,
    AgentCheckpoints,
    Connections,
    Editor,
    Keymap,
    Advanced,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::ProviderAnthropic => "Anthropic",
            Self::ProviderOpenAi => "OpenAI",
            Self::ProviderLocal => "Local / custom",
            Self::AgentCheckpoints => "Checkpoints",
            Self::Connections => "Connections",
            Self::Editor => "Editor",
            Self::Keymap => "Keymap / Hotkeys",
            Self::Advanced => "Advanced",
        }
    }

    fn eyebrow(self) -> &'static str {
        match self {
            Self::General | Self::Appearance | Self::Connections | Self::Editor => "SETTINGS",
            Self::ProviderAnthropic | Self::ProviderOpenAi | Self::ProviderLocal => "PROVIDERS",
            Self::AgentCheckpoints => "AGENT",
            Self::Keymap | Self::Advanced => "SETTINGS",
        }
    }
}

/// Top-level tree entries: a leaf page, or a group with child pages.
struct TreeEntry {
    label: &'static str,
    page: Option<Page>,
    children: &'static [Page],
}

const TREE: [TreeEntry; 8] = [
    TreeEntry {
        label: "General",
        page: Some(Page::General),
        children: &[],
    },
    TreeEntry {
        label: "Appearance",
        page: Some(Page::Appearance),
        children: &[],
    },
    TreeEntry {
        label: "Providers",
        page: None,
        children: &[
            Page::ProviderAnthropic,
            Page::ProviderOpenAi,
            Page::ProviderLocal,
        ],
    },
    TreeEntry {
        label: "Agent",
        page: None,
        children: &[Page::AgentCheckpoints],
    },
    TreeEntry {
        label: "Connections",
        page: Some(Page::Connections),
        children: &[],
    },
    TreeEntry {
        label: "Editor",
        page: Some(Page::Editor),
        children: &[],
    },
    TreeEntry {
        label: "Keymap / Hotkeys",
        page: Some(Page::Keymap),
        children: &[],
    },
    TreeEntry {
        label: "Advanced",
        page: Some(Page::Advanced),
        children: &[],
    },
];

fn row_class(selected: bool) -> &'static str {
    if selected {
        "flex w-full items-center gap-2.5 rounded-[6px] bg-accent/12 px-2.5 py-1.5 text-left text-[13px] text-fg"
    } else {
        "flex w-full items-center gap-2.5 rounded-[6px] px-2.5 py-1.5 text-left text-[13px] text-fg-muted transition hover:bg-fg/5"
    }
}

#[component]
fn IconSearch(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            circle { cx: "11", cy: "11", r: "7" }
            path { d: "m20 20-3.5-3.5" }
        }
    }
}

#[component]
fn IconChevron(class: String, open: bool) -> Element {
    let rotation = if open { "rotate-90" } else { "" };
    rsx! {
        svg {
            class: "{class} {rotation}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            path { d: "m9 6 6 6-6 6" }
        }
    }
}

#[component]
fn IconSliders(class: String) -> Element {
    rsx! {
        svg {
            class: "{class}",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            path { d: "M4 7h10M18 7h2M4 17h2M10 17h10" }
            circle { cx: "16", cy: "7", r: "2" }
            circle { cx: "8", cy: "17", r: "2" }
        }
    }
}

#[component]
pub fn SettingsDialog() -> Element {
    let mut dialog = use_dialog();
    let mut toast = use_toast();
    let mut saved = use_context::<Signal<SettingsState>>();

    // In-memory edits; only written to `saved` and disk on Save.
    let mut draft = use_signal(|| saved.read().clone());
    let mut font_text = use_signal(|| saved.read().font_size.to_string());

    let mut selected = use_signal(|| Page::General);
    let mut providers_open = use_signal(|| true);
    let mut agent_open = use_signal(|| false);

    let input_class = "w-full rounded-[6px] border border-border bg-bg px-3.5 py-2.5 font-mono text-sm text-fg outline-none transition placeholder:text-fg-faint focus:border-accent-border focus:ring-2 focus:ring-accent/10";
    let label_class = "text-[12px] font-medium text-fg-muted";

    let page = selected();
    let current_accent = draft.read().accent;

    rsx! {
        div {
            class: "flex h-[680px] max-h-[95vh] w-[1040px] max-w-[95vw] flex-col overflow-hidden rounded-[12px] border border-accent-border bg-surface font-sans text-fg",
            onclick: move |evt| evt.stop_propagation(),

            // Title bar
            div { class: "flex flex-none items-center justify-between border-b border-border px-5 py-3.5",
                span { class: "font-display text-[16px] font-bold text-fg", "Settings" }
                button {
                    r#type: "button",
                    class: "border-none text-fg-faint transition hover:text-fg",
                    aria_label: "Close settings",
                    onclick: move |_| dialog.0.set(DialogKind::None),
                    "×"
                }
            }

            // Search bar (not wired up yet)
            div { class: "flex-none border-b border-border px-5 py-3",
                div { class: "flex items-center gap-2 rounded-[7px] border border-border bg-bg px-3 py-2",
                    IconSearch { class: "h-4 w-4 text-fg-faint" }
                    input {
                        class: "w-full border-none bg-transparent text-[13px] text-fg outline-none placeholder:text-fg-faint",
                        placeholder: "Search settings…",
                    }
                }
            }

            // Body
            div { class: "flex min-h-0 flex-1",
                // Category tree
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

                // Detail pane
                div { class: "min-w-0 flex-1 overflow-y-auto p-8",
                    div { class: "mb-6 flex flex-col gap-1",
                        span { class: "font-mono text-[10px] tracking-[0.14em] text-fg-faint", "{page.eyebrow()}" }
                        h2 { class: "font-display text-[19px] font-bold text-fg", "{page.title()}" }
                    }

                    if page == Page::General {
                        div { class: "flex max-w-[600px] flex-col gap-[18px]",
                            div { class: "flex flex-col gap-2",
                                span { class: label_class, "Theme / accent color" }
                                div { class: "flex items-center gap-2",
                                    for accent in AccentColor::ALL {
                                        button {
                                            key: "{accent.label()}",
                                            r#type: "button",
                                            aria_label: accent.label(),
                                            aria_pressed: current_accent == accent,
                                            class: if current_accent == accent {
                                                "flex items-center gap-2 rounded-[6px] border border-accent-border bg-accent/12 px-3 py-2 text-[13px] text-fg"
                                            } else {
                                                "flex items-center gap-2 rounded-[6px] border border-border px-3 py-2 text-[13px] text-fg-muted transition hover:bg-fg/5"
                                            },
                                            onclick: move |_| draft.with_mut(|d| d.set_accent(accent)),
                                            span {
                                                class: "h-3 w-3 rounded-full",
                                                style: "background-color: {accent.hex()};",
                                            }
                                            "{accent.label()}"
                                        }
                                    }
                                }
                            }
                            div { class: "flex flex-col gap-2",
                                label { r#for: "settings-font-size", class: label_class, "Font size ({MIN_FONT_SIZE}–{MAX_FONT_SIZE} px)" }
                                input {
                                    id: "settings-font-size",
                                    class: "{input_class} max-w-[140px]",
                                    r#type: "number",
                                    min: "{MIN_FONT_SIZE}",
                                    max: "{MAX_FONT_SIZE}",
                                    value: "{font_text}",
                                    oninput: move |event| {
                                        let text = event.value();
                                        draft.with_mut(|d| d.set_font_size_from_input(&text));
                                        font_text.set(text);
                                    },
                                }
                            }
                        }
                    } else {
                        p { class: "text-[13px] text-fg-faint", "These settings are not available yet." }
                    }
                }
            }

            // Footer
            div { class: "flex flex-none items-center justify-end gap-2 border-t border-border px-5 py-3.5",
                button {
                    r#type: "button",
                    class: "rounded-[6px] border border-border px-4 py-2.5 text-sm text-fg transition",
                    onclick: move |_| dialog.0.set(DialogKind::None),
                    "Cancel"
                }
                button {
                    r#type: "button",
                    class: "rounded-[6px] border border-accent-border bg-accent px-4 py-2.5 text-sm font-medium text-bg transition hover:opacity-90 focus:outline-none focus:ring-2 focus:ring-accent/30",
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
