use dioxus::prelude::*;

use super::keys::{next_index, previous_index};
use crate::agent::commands::{is_command, parse_slash_command, SlashCommand};
use crate::agent::models::{
    filter_providers, selectable_models, ListSource, ModelRef, ProviderModels,
};
use crate::agent::{ApiKeySource, KadeAgentProvider, ProviderKeySources};
use crate::components::{js, Backdrop};
use crate::components::{IconCheck, IconCodeBrackets};
use crate::contexts::ProviderKeyStatus;
use crate::session::ModelLists;

pub const AGENT_INPUT_ID: &str = "agent-input";
const PICKER_INPUT_ID: &str = "model-picker-input";

/// Focuses the input with `id`, caret at the end. Only called once the
/// target input is already in the DOM (from its own `onmounted`, or for the
/// composer's input that stays mounted underneath).
pub fn focus_input_at_end(id: &str) {
    js::focus_at_end(id);
}

/// Renders `text` with its slash-command token (if any) in the accent color.
/// Laid over a `text-transparent` input so the input keeps the caret and
/// editing while this provides the coloring — same overlay technique as
/// the SQL editor's syntax highlighting.
#[component]
pub fn SlashCommandText(text: String) -> Element {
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

/// Whether the picker offers `provider`'s models: it has an API key.
fn provider_ready(provider: KadeAgentProvider, keys: ProviderKeySources) -> bool {
    keys.get(provider) != ApiKeySource::Missing
}

/// Unique per provider: the same model id can be served by two of them.
fn option_id(model: &ModelRef) -> String {
    format!("model-option-{}-{}", model.provider.slug(), model.id)
}

/// The selected model when its provider's live list no longer offers it.
/// It's still shown (and still selected) rather than silently replaced.
fn retired_selection<'a>(list: &ProviderModels, selected: &'a ModelRef) -> Option<&'a str> {
    (list.provider == selected.provider
        && list.source == ListSource::Live
        && list.find(&selected.id).is_none())
    .then_some(selected.id.as_str())
}

/// Keeps the highlighted row visible as the arrow keys move it.
fn scroll_option_into_view(model: &ModelRef) {
    js::scroll_into_view_nearest(&option_id(model));
}

/// What Enter picks: an exactly typed id wins over the highlighted row.
/// Either way only a ready provider's model is in `choices`.
fn enter_choice(choices: &[ModelRef], args: &str, highlighted: usize) -> Option<ModelRef> {
    choices
        .iter()
        .find(|model| model.id == args.trim())
        .or_else(|| choices.get(highlighted % choices.len().max(1)))
        .cloned()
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
/// closes the picker and hands the text back to the composer. Only models
/// whose provider has an API key can be picked; a provider without one
/// offers to open its settings page instead.
#[component]
pub fn ModelPicker(
    query: Signal<String>,
    selected: ModelRef,
    on_select: EventHandler<ModelRef>,
    on_close: EventHandler<()>,
    on_open_settings: EventHandler<KadeAgentProvider>,
) -> Element {
    let mut query = query;
    let provider_keys = use_context::<ProviderKeyStatus>().0;
    let model_lists = use_context::<ModelLists>().0;
    let initial_selected = selected.clone();
    let mut highlighted = use_signal(move || {
        let text = query.peek().clone();
        let args = parse_slash_command(&text).map_or("", |parsed| parsed.args);
        let keys = *provider_keys.peek();
        let lists = model_lists.peek();
        selectable_models(&filter_providers(&lists, args), |provider| {
            provider_ready(provider, keys)
        })
        .iter()
        .position(|model| *model == initial_selected)
        .unwrap_or(0)
    });

    let text = query();
    let args = parse_slash_command(&text)
        .map_or("", |parsed| parsed.args)
        .to_string();
    let keys = provider_keys();
    let lists = model_lists();
    let providers = filter_providers(&lists, &args);
    let choices = selectable_models(&providers, |provider| provider_ready(provider, keys));
    let highlighted_model = choices.get(highlighted() % choices.len().max(1)).cloned();
    let mut move_highlight = {
        let choices = choices.clone();
        move |index: usize| {
            highlighted.set(index);
            if let Some(model) = choices.get(index % choices.len().max(1)) {
                scroll_option_into_view(model);
            }
        }
    };

    let mut dismiss = move || {
        query.set(String::new());
        on_close.call(());
    };

    rsx! {
        Backdrop { on_close: move |()| dismiss(),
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
                            onmounted: move |_| {
                                focus_input_at_end(PICKER_INPUT_ID);
                                // The current model may be below the fold.
                                if let Some(model) = &highlighted_model {
                                    scroll_option_into_view(model);
                                }
                            },
                            oninput: move |event| {
                                let value = event.value();
                                let still_model = is_command(&value, SlashCommand::Model);
                                query.set(value);
                                highlighted.set(0);
                                if !still_model {
                                    on_close.call(());
                                }
                            },
                            onkeydown: move |event: KeyboardEvent| match event.key() {
                                    Key::ArrowDown => {
                                        event.prevent_default();
                                        move_highlight(next_index(highlighted(), choices.len()));
                                    }
                                    Key::ArrowUp => {
                                        event.prevent_default();
                                        move_highlight(previous_index(highlighted(), choices.len()));
                                    }
                                    Key::Enter => {
                                        event.prevent_default();
                                        if let Some(model) = enter_choice(&choices, &args, highlighted()) {
                                            on_select.call(model);
                                        }
                                    }
                                    Key::Escape => {
                                        event.prevent_default();
                                        dismiss();
                                    }
                                    _ => {}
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
                            key: "{group.list.provider.slug()}",
                            class: "flex flex-col gap-0.5",
                            div {
                                class: "flex items-baseline justify-between px-3 pb-2 pt-2 font-mono text-[11px] uppercase tracking-[0.12em] text-fg-faint",
                                span { "{group.list.provider.display_name()}" }
                                if group.list.refreshing && group.list.source == ListSource::Catalog {
                                    span {
                                        class: "normal-case tracking-normal",
                                        "Updating models…"
                                    }
                                }
                            }
                            if provider_ready(group.list.provider, keys) {
                                if let Some(id) = retired_selection(group.list, &selected) {
                                    div {
                                        id: "model-unavailable",
                                        aria_disabled: "true",
                                        class: "flex cursor-not-allowed items-center gap-3 px-3 py-2.5",
                                        span { class: "h-2 w-2 flex-shrink-0 rounded-full border border-fg-faint" }
                                        div {
                                            class: "flex min-w-0 flex-1 flex-col",
                                            span { class: "font-mono text-[14px] text-fg-faint", "{id}" }
                                            span { class: "font-sans text-[13px] text-fg-faint/70",
                                                "No longer offered by {group.list.provider.display_name()} — pick another"
                                            }
                                        }
                                        IconCheck { class: "h-4 w-4 flex-shrink-0 text-fg-faint" }
                                    }
                                }
                                for model in group.models {
                                    {
                                        let model_ref = ModelRef::new(group.list.provider, model.id.clone());
                                        let is_highlighted = highlighted_model.as_ref() == Some(&model_ref);
                                        let is_selected = model_ref == selected;
                                        let hover_ref = model_ref.clone();
                                        let choices = choices.clone();
                                        rsx! {
                                            button {
                                                key: "{model.id}",
                                                id: option_id(&model_ref),
                                                r#type: "button",
                                                class: row_class(is_highlighted),
                                                onmousedown: move |event| event.prevent_default(),
                                                onmouseenter: move |_| {
                                                    if let Some(index) = choices.iter().position(|choice| *choice == hover_ref) {
                                                        highlighted.set(index);
                                                    }
                                                },
                                                onclick: move |_| on_select.call(model_ref.clone()),
                                                span { class: "h-2 w-2 flex-shrink-0 rounded-full bg-success" }
                                                div {
                                                    class: "flex min-w-0 flex-1 flex-col",
                                                    span { class: "font-mono text-[14px] text-fg", "{model.id}" }
                                                    if let Some(description) = &model.description {
                                                        span { class: "font-sans text-[13px] text-fg-muted", "{description}" }
                                                    }
                                                }
                                                if is_selected {
                                                    IconCheck { class: "h-4 w-4 flex-shrink-0 text-accent" }
                                                }
                                            }
                                        }
                                    }
                                }
                            } else {
                                // No key yet: its models stay hidden, and this row
                                // leads to where the key is added.
                                {
                                    let provider = group.list.provider;
                                    rsx! {
                                        button {
                                            r#type: "button",
                                            class: "flex w-full items-center gap-3 rounded-[8px] px-3 py-2.5 text-left transition hover:bg-fg/5",
                                            onmousedown: move |event| event.prevent_default(),
                                            onclick: move |_| on_open_settings.call(provider),
                                            span { class: "h-2 w-2 flex-shrink-0 rounded-full border border-fg-faint" }
                                            div {
                                                class: "flex min-w-0 flex-1 flex-col",
                                                span { class: "font-mono text-[14px] text-fg-muted", "No API key" }
                                                span { class: "font-sans text-[13px] text-fg-faint",
                                                    "Add one in Settings → Providers → {provider.display_name()}"
                                                }
                                            }
                                        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::models::ProviderModels;

    fn choices() -> Vec<ModelRef> {
        vec![
            ModelRef::new(KadeAgentProvider::Anthropic, "claude-sonnet-4-5"),
            ModelRef::new(KadeAgentProvider::Anthropic, "claude-opus-4-5"),
        ]
    }

    #[test]
    fn enter_prefers_an_exactly_typed_id_over_the_highlight() {
        assert_eq!(
            enter_choice(&choices(), " claude-opus-4-5 ", 0).map(|m| m.id),
            Some("claude-opus-4-5".to_string())
        );
        assert_eq!(
            enter_choice(&choices(), "claude", 3).map(|m| m.id),
            Some("claude-opus-4-5".to_string())
        );
        assert_eq!(enter_choice(&[], "x", 0), None);
    }

    #[test]
    fn a_provider_needs_a_key_to_be_ready() {
        let mut keys = ProviderKeySources::load();
        keys.set(KadeAgentProvider::OpenAi, ApiKeySource::Missing);
        assert!(!provider_ready(KadeAgentProvider::OpenAi, keys));
        keys.set(KadeAgentProvider::OpenAi, ApiKeySource::Keychain);
        assert!(provider_ready(KadeAgentProvider::OpenAi, keys));
    }

    #[test]
    fn option_ids_include_the_provider() {
        let model = ModelRef::new(KadeAgentProvider::OpenCodeGo, "gpt-6-luna");
        assert_eq!(option_id(&model), "model-option-opencode-go-gpt-6-luna");
    }

    #[test]
    fn a_selection_missing_from_the_live_list_is_shown_as_retired() {
        let live = [crate::agent::models::FetchedModel::new(
            "claude-sonnet-4-5",
            Some(crate::agent::provider::ModelWire::Anthropic),
        )];
        let list = ProviderModels::build(KadeAgentProvider::Anthropic, Some(&live));
        let gone = ModelRef::new(KadeAgentProvider::Anthropic, "claude-old");
        assert_eq!(retired_selection(&list, &gone), Some("claude-old"));
        let kept = ModelRef::new(KadeAgentProvider::Anthropic, "claude-sonnet-4-5");
        assert_eq!(retired_selection(&list, &kept), None);
        let catalog = ProviderModels::build(KadeAgentProvider::Anthropic, None);
        assert_eq!(retired_selection(&catalog, &gone), None);
    }
}
