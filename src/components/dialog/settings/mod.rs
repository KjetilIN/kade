//! The Settings window: a page tree on the left, the selected page on the
//! right, and Save / Cancel at the bottom.

mod agent;
mod appearance;
mod draft;
mod editor;
mod general;
mod keymap;
mod nav;
mod provider_key;
mod tree;

use std::collections::HashSet;
use std::time::Duration;

use dioxus::prelude::*;

use crate::agent::{KadeAgentProvider, ProviderKeySources};
use crate::components::{js, Button, ButtonVariant, IconButton, IconSearch};
use crate::contexts::{
    ProviderKeyStatus, SettingsShowGeneration, SettingsTarget, SettingsTargetRequest,
};
use crate::state::SettingsState;
use agent::AgentPage;
use appearance::AppearancePage;
use draft::{use_settings_draft, SettingsDraft};
use editor::EditorPage;
use general::GeneralPage;
use keymap::KeymapPage;
use nav::{SettingsNav, PROVIDERS_GROUP};
use provider_key::ProviderKeyPage;
use tree::Page;

/// How long a provider page gets to render before its key field is focused.
const FOCUS_DELAY: Duration = Duration::from_millis(50);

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
    let edits = use_settings_draft(saved);
    let mut selected = use_signal(|| Page::General);
    let mut open_groups = use_signal(|| HashSet::from([PROVIDERS_GROUP]));

    // Runs on mount and on every reopen.
    use_effect(move || {
        show_generation.0.track();
        save_error.set(None);
        provider_keys.set(ProviderKeySources::load());
        // `peek`: only a reopen should apply a target, not setting one.
        let requested = *target.peek();
        if let Some(SettingsTarget::ProviderKey(provider)) = requested {
            target.set(None);
            selected.set(Page::for_provider(provider));
            open_groups.with_mut(|groups| {
                groups.insert(PROVIDERS_GROUP);
            });
            let input_id = format!("{}-api-key", provider_key::slug(provider));
            spawn(async move {
                tokio::time::sleep(FOCUS_DELAY).await;
                js::focus(&input_id);
            });
        }
        edits.reset(saved.read().clone());
    });

    let has_hotkey_conflicts = !edits.draft.read().hotkeys.conflicts().is_empty();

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
                SettingsNav { selected, open_groups, provider_keys }
                SettingsPage { page: selected(), edits, provider_keys }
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
                        let next = edits.to_save(&saved.read());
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

/// The selected page, under its heading.
#[component]
fn SettingsPage(
    page: Page,
    edits: SettingsDraft,
    provider_keys: Signal<ProviderKeySources>,
) -> Element {
    let SettingsDraft {
        draft,
        font_text,
        query_timeout_text,
        row_limit_text,
        editor_font_size_text,
        tab_width_text,
    } = edits;
    rsx! {
        div { class: "min-w-0 flex-1 overflow-y-auto p-8",
            div { class: "mb-6 flex flex-col gap-1",
                span { class: "font-mono text-[10px] tracking-[0.14em] text-fg-faint", "{page.eyebrow()}" }
                h2 { class: "font-display text-[19px] font-bold text-fg", "{page.title()}" }
            }

            match page {
                Page::General => rsx! {
                    GeneralPage { draft, font_text, query_timeout_text, row_limit_text }
                },
                Page::Appearance => rsx! {
                    AppearancePage { draft }
                },
                Page::Editor => rsx! {
                    EditorPage { draft, editor_font_size_text, tab_width_text }
                },
                Page::Keymap => rsx! {
                    KeymapPage { draft }
                },
                Page::Agent => rsx! {
                    AgentPage { draft }
                },
                Page::ProviderAnthropic => rsx! {
                    ProviderKeyPage { provider: KadeAgentProvider::Anthropic, key_sources: provider_keys }
                },
                Page::ProviderOpenCodeGo => rsx! {
                    ProviderKeyPage { provider: KadeAgentProvider::OpenCodeGo, key_sources: provider_keys }
                },
                Page::ProviderOpenAi => rsx! {
                    ProviderKeyPage { provider: KadeAgentProvider::OpenAi, key_sources: provider_keys }
                },
                Page::ProviderLocal | Page::Connections | Page::Advanced => rsx! {
                    p { class: "text-[13px] text-fg-faint", "These settings are not available yet." }
                },
            }
        }
    }
}
