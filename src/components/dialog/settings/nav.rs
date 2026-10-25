//! The Settings window's page tree.

use std::collections::HashSet;

use dioxus::prelude::*;

use super::tree::{row_class, Page, TREE};
use crate::agent::{ApiKeySource, ProviderKeySources};
use crate::components::{
    HexagonMark, IconChevron, IconCodeBrackets, IconDatabase, IconKeyboard, IconList, IconPlug,
    IconSliders, IconSun,
};

/// The group of the tree holding the provider pages.
pub const PROVIDERS_GROUP: &str = "Providers";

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
pub fn SettingsNav(
    selected: Signal<Page>,
    /// The labels of the groups that are expanded.
    open_groups: Signal<HashSet<&'static str>>,
    provider_keys: Signal<ProviderKeySources>,
) -> Element {
    let mut selected = selected;
    let mut open_groups = open_groups;
    let page = selected();

    rsx! {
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
                        let label = entry.label;
                        let is_providers = label == PROVIDERS_GROUP;
                        let open = open_groups.read().contains(label);
                        rsx! {
                            button {
                                key: "{label}",
                                r#type: "button",
                                class: row_class(false),
                                onclick: move |_| {
                                    open_groups.with_mut(|groups| {
                                        if !groups.remove(label) {
                                            groups.insert(label);
                                        }
                                    });
                                },
                                IconChevron { class: "h-4 w-4 flex-none transition", open }
                                {tree_icon(label)}
                                span { "{label}" }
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
    }
}
