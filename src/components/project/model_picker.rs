use dioxus::prelude::*;

use super::input::{next_suggestion_index, prev_suggestion_index};
use crate::agent::commands::{is_command, parse_slash_command, SlashCommand};
use crate::agent::providers::{filter_providers, is_selectable, selectable_ids};
use crate::components::{IconCheck, IconCodeBrackets};

pub(super) const AGENT_INPUT_ID: &str = "agent-input";
const PICKER_INPUT_ID: &str = "model-picker-input";

/// Focuses the input with `id` and puts the caret at the end of its text.
/// Dioxus desktop has no Rust-side caret API (see the composer's comments
/// on the same limitation), and `MountedData::set_focus` alone leaves the
/// caret wherever the webview decides — so this goes through a JS eval.
/// Only called once the target input is already in the DOM (from its own
/// `onmounted`, or for the composer's input that stays mounted underneath).
pub(super) fn focus_input_at_end(id: &str) {
    let _ = document::eval(&format!(
        "const el = document.getElementById('{id}'); \
         if (el) {{ el.focus(); const end = el.value.length; el.setSelectionRange(end, end); }}"
    ));
}

/// Renders `text` with its slash-command token (if any) in the accent color.
/// Laid over a `text-transparent` input so the input keeps the caret and
/// editing while this provides the coloring — same overlay technique as
/// the SQL editor's syntax highlighting.
#[component]
pub(super) fn SlashCommandText(text: String) -> Element {
    let (before, command, after) = parse_slash_command(&text).map_or_else(
        || (text.clone(), String::new(), String::new()),
        |parsed| {
            (
                text[..parsed.span.start].to_string(),
                text[parsed.span.clone()].to_string(),
                text[parsed.span.end..].to_string(),
            )
        },
    );
    rsx! {
        span { class: "text-fg", "{before}" }
        span { class: "text-accent", "{command}" }
        span { class: "text-fg", "{after}" }
    }
}

const fn row_class(highlighted: bool) -> &'static str {
    if highlighted {
        "flex w-full items-center gap-3 rounded-[8px] bg-accent/12 px-3 py-2.5 text-left"
    } else {
        "flex w-full items-center gap-3 rounded-[8px] px-3 py-2.5 text-left"
    }
}

/// The `/model` picker: a centered overlay whose header input shares the
/// composer's text (`query`), so typing continues the command — `/model op`
/// filters to opus. Editing the text so it's no longer a `/model` command
/// closes the picker and hands the text back to the composer.
#[component]
pub fn ModelPicker(
    query: Signal<String>,
    selected_model: String,
    on_select: EventHandler<String>,
    on_close: EventHandler<()>,
) -> Element {
    let mut query = query;
    let initial_selected = selected_model.clone();
    let mut highlighted = use_signal(move || {
        let text = query.peek().clone();
        let args = parse_slash_command(&text).map_or("", |parsed| parsed.args);
        selectable_ids(&filter_providers(args))
            .iter()
            .position(|id| *id == initial_selected)
            .unwrap_or(0)
    });

    let text = query();
    let args = parse_slash_command(&text)
        .map_or("", |parsed| parsed.args)
        .to_string();
    let providers = filter_providers(&args);
    let ids = selectable_ids(&providers);
    let highlighted_id = ids.get(highlighted() % ids.len().max(1)).copied();

    let mut dismiss = move || {
        query.set(String::new());
        on_close.call(());
    };

    rsx! {
        div {
            class: "fixed inset-0 z-50 flex items-center justify-center bg-backdrop/72",
            onclick: move |_| dismiss(),
            div {
                role: "dialog",
                aria_label: "Switch model",
                class: "w-[560px] max-w-[calc(100vw-32px)] overflow-hidden rounded-[12px] border border-accent-border bg-surface shadow-2xl",
                onclick: move |event| event.stop_propagation(),
                div {
                    class: "flex items-center gap-3 border-b border-border px-5 py-4 font-mono",
                    IconCodeBrackets { class: "h-4 w-4 flex-shrink-0 text-fg-faint" }
                    div {
                        class: "relative min-w-0 flex-1 text-[15px]",
                        div {
                            class: "pointer-events-none absolute inset-0 flex items-center overflow-hidden whitespace-pre",
                            SlashCommandText { text: text.clone() }
                        }
                        input {
                            id: PICKER_INPUT_ID,
                            r#type: "text",
                            value: "{text}",
                            class: "w-full bg-transparent text-transparent outline-none",
                            style: "caret-color: var(--color-fg);",
                            spellcheck: "false",
                            autocorrect: "off",
                            autocapitalize: "off",
                            onmounted: move |_| focus_input_at_end(PICKER_INPUT_ID),
                            oninput: move |event| {
                                let value = event.value();
                                let still_model = is_command(&value, SlashCommand::Model);
                                query.set(value);
                                highlighted.set(0);
                                if !still_model {
                                    on_close.call(());
                                }
                            },
                            onkeydown: {
                                let ids = ids.clone();
                                move |event: KeyboardEvent| match event.key() {
                                    Key::ArrowDown => {
                                        event.prevent_default();
                                        highlighted.set(next_suggestion_index(highlighted(), ids.len()));
                                    }
                                    Key::ArrowUp => {
                                        event.prevent_default();
                                        highlighted.set(prev_suggestion_index(highlighted(), ids.len()));
                                    }
                                    Key::Enter => {
                                        event.prevent_default();
                                        // An exactly typed id wins over the highlight; either
                                        // way only a configured provider's model gets through.
                                        let choice = if is_selectable(&args) {
                                            Some(args.as_str())
                                        } else {
                                            ids.get(highlighted() % ids.len().max(1)).copied()
                                        };
                                        if let Some(id) = choice {
                                            on_select.call(id.to_string());
                                        }
                                    }
                                    Key::Escape => {
                                        event.prevent_default();
                                        dismiss();
                                    }
                                    _ => {}
                                }
                            },
                        }
                    }
                    span {
                        class: "flex-shrink-0 text-[12px] text-fg-faint",
                        "{SlashCommand::Model.description()}"
                    }
                }
                div {
                    class: "max-h-[360px] overflow-y-auto px-2 py-3",
                    if providers.is_empty() {
                        p {
                            class: "px-3 py-2 text-[13px] text-fg-faint",
                            "No models match “{args}”"
                        }
                    }
                    for group in providers {
                        div {
                            key: "{group.provider.name}",
                            class: "flex flex-col gap-0.5",
                            div {
                                class: "px-3 pb-2 pt-2 font-mono text-[11px] uppercase tracking-[0.12em] text-fg-faint",
                                "{group.provider.name}"
                            }
                            if group.provider.configured {
                                for model in group.models {
                                    button {
                                        key: "{model.id}",
                                        r#type: "button",
                                        class: row_class(highlighted_id == Some(model.id)),
                                        onmousedown: move |event| event.prevent_default(),
                                        onmouseenter: {
                                            let ids = ids.clone();
                                            move |_| {
                                                if let Some(index) = ids.iter().position(|id| *id == model.id) {
                                                    highlighted.set(index);
                                                }
                                            }
                                        },
                                        onclick: move |_| on_select.call(model.id.to_string()),
                                        span { class: "h-2 w-2 flex-shrink-0 rounded-full bg-success" }
                                        div {
                                            class: "flex min-w-0 flex-1 flex-col",
                                            span { class: "font-mono text-[14px] text-fg", "{model.id}" }
                                            span { class: "font-sans text-[13px] text-fg-muted", "{model.description}" }
                                        }
                                        if model.id == selected_model {
                                            IconCheck { class: "h-4 w-4 flex-shrink-0 text-accent" }
                                        }
                                    }
                                }
                            } else {
                                // Listed so the provider is discoverable, but never
                                // highlightable or selectable until it's configured.
                                div {
                                    aria_disabled: "true",
                                    class: "flex cursor-not-allowed items-center gap-3 px-3 py-2.5",
                                    span { class: "h-2 w-2 flex-shrink-0 rounded-full border border-fg-faint" }
                                    div {
                                        class: "flex min-w-0 flex-1 flex-col",
                                        span { class: "font-mono text-[14px] text-fg-faint", "Not configured" }
                                        span { class: "font-sans text-[13px] text-fg-faint/70", "Add an API key in Settings → Providers" }
                                    }
                                }
                            }
                        }
                    }
                }
                div {
                    class: "flex items-center gap-5 border-t border-border px-5 py-3 font-mono text-[12px] text-fg-faint",
                    for (keys , label) in [("↑↓", "navigate"), ("↵", "select"), ("esc", "close")] {
                        span {
                            key: "{label}",
                            class: "flex items-center gap-2",
                            kbd { class: "rounded-[4px] border border-border px-1.5 py-0.5", "{keys}" }
                            "{label}"
                        }
                    }
                }
            }
        }
    }
}
