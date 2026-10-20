use dioxus::prelude::*;

use crate::agent::core::{ApiKeySource, KadeAgentProvider, ProviderKeySources};
use crate::components::dialog::{
    ProviderKeyStatus, SettingsShowGeneration, SettingsTarget, SettingsTargetRequest,
};
use crate::components::{
    Button, ButtonVariant, HexagonMark, IconButton, IconChevron, IconCodeBrackets, IconDatabase,
    IconKeyboard, IconList, IconPlug, IconSearch, IconSliders, IconSun,
};
use crate::state::SettingsState;

mod agent;
mod appearance;
mod editor;
mod general;
mod keymap;
mod provider_key;
mod tree;

use agent::AgentPage;
use appearance::AppearancePage;
use editor::EditorPage;
use general::GeneralPage;
use keymap::KeymapPage;
use provider_key::ProviderKeyPage;
use tree::{row_class, Page, TREE};

const MAIN_CSS: Asset = asset!("/assets/styling/main.css");
const TAILWIND_CSS: Asset = asset!("/assets/tailwind.css");

/// Root component for the Settings window. This is a separate native OS
/// window (see `main.rs`'s `CmdOrCtrl+,` handler), not an overlay inside the
/// main window, so its `VirtualDom` has none of the main window's provided
/// contexts — `saved`/`show_generation` are passed in explicitly instead,
/// and it links its own stylesheets.
///
/// Created once (hidden) at app startup and reused for the app's lifetime
/// (shown/hidden, never destroyed/recreated) — see `main.rs` — so a brand
/// new native webview (and the OS loading spinner that comes with one) is
/// never created on the user's `CmdOrCtrl+,` path, only once, invisibly, at
/// launch.
#[component]
pub fn SettingsWindowRoot(
    saved: Signal<SettingsState>,
    show_generation: SettingsShowGeneration,
    provider_keys: ProviderKeyStatus,
    target: SettingsTargetRequest,
) -> Element {
    rsx! {
        // The real theme comes from `main.css`/`tailwind.css` below, but
        // those are external requests — for however long they take to load,
        // this window would otherwise show the browser/OS default chrome:
        // a white page, and native (non-Tailwind-reset) buttons/inputs —
        // gray bezeled buttons, white number-input spinners. Inlined
        // `<style>` is part of the first HTML payload itself, so it applies
        // on the very first frame, before that gap can ever be visible (same
        // values the real stylesheets set, so there's no flash of a
        // *different* look once they load — just Tailwind's own Preflight
        // reset, pulled forward).
        style {
            "
            html, body {{ background-color: #101613; color: #dde6df; margin: 0; }}
            // No `border` reset here: Tailwind's own Preflight already
            // zeroes every element's border-width via a universal `*`
            // selector, and a `button, input {{ border: none; }}` rule
            // sits *above* that in specificity (a type selector beats the
            // universal one) — it'd permanently pin border-style to
            // `none`, so later `border`/`border-{{color}}` utility classes
            // (which only set width/color, not style) could set a width
            // and color but the border would still never actually render.
            button, input {{
                appearance: none;
                background-color: transparent;
                color: inherit;
                font: inherit;
            }}
            "
        }
        document::Link { rel: "stylesheet", href: MAIN_CSS }
        document::Link { rel: "stylesheet", href: TAILWIND_CSS }
        div {
            style: "display: contents; {saved.read().root_style()}",
            SettingsPanel { saved, show_generation, provider_keys, target }
        }
    }
}

/// The nav icon for a top-level tree entry, matched by its label — a
/// semantic icon per section rather than one icon reused everywhere.
fn tree_icon(label: &str) -> Element {
    const CLASS: &str = "h-4 w-4 flex-none";
    match label {
        "General" => rsx! { IconList { class: CLASS } },
        "Appearance" => rsx! { IconSun { class: CLASS } },
        "Providers" => rsx! { IconPlug { class: CLASS } },
        "Agent" => rsx! { HexagonMark { class: CLASS } },
        "Connections" => rsx! { IconDatabase { class: CLASS } },
        "Editor" => rsx! { IconCodeBrackets { class: CLASS } },
        "Keymap" => rsx! { IconKeyboard { class: CLASS } },
        _ => rsx! { IconSliders { class: CLASS } },
    }
}

/// A provider's sidebar dot: filled once it has a key, an outline otherwise.
const fn provider_dot_class(configured: bool) -> &'static str {
    if configured {
        "h-2 w-2 flex-none rounded-full bg-accent"
    } else {
        "h-2 w-2 flex-none rounded-full border border-fg-faint"
    }
}

#[component]
fn SettingsPanel(
    mut saved: Signal<SettingsState>,
    show_generation: SettingsShowGeneration,
    provider_keys: ProviderKeyStatus,
    target: SettingsTargetRequest,
) -> Element {
    let mut provider_keys = provider_keys.0;
    let mut target = target.0;
    let mut save_error = use_signal(|| None::<String>);

    // In-memory edits; only written to `saved` and disk on Save. The window
    // is never recreated once shown (see `SettingsWindowRoot`), so these
    // don't get a fresh `use_signal` initializer each time it reopens —
    // the effect below resyncs them from `saved` on every reopen instead
    // (including the first one, since it also runs on mount).
    let mut draft = use_signal(|| saved.read().clone());
    let mut font_text = use_signal(|| saved.read().font_size.to_string());
    let mut query_timeout_text = use_signal(|| saved.read().query_timeout_secs.to_string());
    let mut row_limit_text = use_signal(|| saved.read().default_row_limit.to_string());
    let mut editor_font_size_text = use_signal(|| saved.read().editor_font_size.to_string());
    let mut tab_width_text = use_signal(|| saved.read().tab_width.to_string());
    let mut selected = use_signal(|| Page::General);
    let mut providers_open = use_signal(|| true);
    let mut agent_open = use_signal(|| false);

    use_effect(move || {
        show_generation.0.read();
        save_error.set(None);
        provider_keys.set(ProviderKeySources::load());
        // `peek`: only a reopen should apply a target, not setting one.
        let requested = *target.peek();
        if let Some(SettingsTarget::ProviderKey(provider)) = requested {
            target.set(None);
            selected.set(Page::for_provider(provider));
            providers_open.set(true);
            let input_id = format!("{}-api-key", provider_key::slug(provider));
            // After the page has rendered its input.
            spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                document::eval(&format!("document.getElementById({input_id:?})?.focus()"));
            });
        }
        let current = saved.read().clone();
        font_text.set(current.font_size.to_string());
        query_timeout_text.set(current.query_timeout_secs.to_string());
        row_limit_text.set(current.default_row_limit.to_string());
        editor_font_size_text.set(current.editor_font_size.to_string());
        tab_width_text.set(current.tab_width.to_string());
        draft.set(current);
    });

    let page = selected();
    let has_hotkey_conflicts = !draft.read().hotkeys.conflicts().is_empty();

    rsx! {
        div {
            class: "flex h-screen w-screen flex-col overflow-hidden bg-surface font-sans text-fg",

            div { class: "flex flex-none items-center justify-between border-b border-border px-5 py-3.5",
                span { class: "font-display text-[16px] font-bold text-fg", "Settings" }
                IconButton {
                    aria_label: "Close settings".to_string(),
                    onclick: move |_| dioxus::desktop::window().close(),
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
                                {tree_icon(entry.label)}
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
                                        {tree_icon(entry.label)}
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
                                                    span {
                                                        class: provider_dot_class(
                                                            child
                                                                .provider()
                                                                .is_some_and(|provider| {
                                                                    provider_keys().get(provider) != ApiKeySource::Missing
                                                                }),
                                                        ),
                                                    }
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
                    } else if page == Page::Agent {
                        AgentPage { draft }
                    } else if page == Page::ProviderAnthropic {
                        ProviderKeyPage { provider: KadeAgentProvider::Anthropic, key_sources: provider_keys }
                    } else if page == Page::ProviderOpenCodeGo {
                        ProviderKeyPage { provider: KadeAgentProvider::OpenCodeGo, key_sources: provider_keys }
                    } else if page == Page::ProviderOpenAi {
                        ProviderKeyPage { provider: KadeAgentProvider::OpenAi, key_sources: provider_keys }
                    } else {
                        p { class: "text-[13px] text-fg-faint", "These settings are not available yet." }
                    }
                }
            }

            if let Some(message) = save_error() {
                div { class: "flex-none border-t border-border px-5 py-2 text-[12px] text-error", "{message}" }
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
                    onclick: move |_| dioxus::desktop::window().close(),
                    "Cancel"
                }
                Button {
                    variant: ButtonVariant::Primary,
                    button_type: "button".to_string(),
                    disabled: has_hotkey_conflicts,
                    onclick: move |_| {
                        let mut next = draft.read().clone();
                        // Picked from the composer's `/model` picker, not
                        // edited here — keep whatever's current rather than
                        // the possibly stale copy in `draft`.
                        next.selected_model.clone_from(&saved.read().selected_model);
                        next.selected_provider.clone_from(&saved.read().selected_provider);
                        if let Err(error) = next.save() {
                            save_error.set(Some(format!("Could not save settings: {error}")));
                            return;
                        }
                        saved.set(next);
                        dioxus::desktop::window().close();
                    },
                    "Save"
                }
            }
        }
    }
}
