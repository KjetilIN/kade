use dioxus::prelude::*;

use crate::components::LABEL_CLASS;
use crate::state::{AccentColor, SettingsState, ThemeMode};

#[component]
pub(super) fn AppearancePage(mut draft: Signal<SettingsState>) -> Element {
    let current_accent = draft.read().accent;
    let current_theme: ThemeMode = draft.read().theme;

    rsx! {
        div { class: "flex max-w-[600px] flex-col gap-[18px]",
            div { class: "flex flex-col gap-2",
                span { class: LABEL_CLASS, "Theme / accent color" }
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
                                style: "background-color: {accent.hex(current_theme)};",
                            }
                            "{accent.label()}"
                        }
                    }
                }
            }
            // The light/dark theme switcher (#103, Batch 3) mounts below the
            // accent picker once it exists — this page is its home.
        }
    }
}
