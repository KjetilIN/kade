//! The SQL editor: a transparent textarea over a syntax-highlighted copy
//! of its text, a line-number gutter, and the autocomplete list.

use dioxus::prelude::*;

use super::keys::{next_index, previous_index, sql_editor_action, KeyAction, Keystroke};
use super::state::{Composer, InputSubmission};
use crate::components::syntax::syntax_class;
use crate::sql::autocomplete;
use crate::sql::highlight::{apply_error_marker, highlighted_spans};

#[component]
pub fn SqlEditor(
    composer: Composer,
    suggestions: Vec<String>,
    /// Font settings shared by the textarea, the overlay and the gutter, so
    /// they stay pixel-aligned.
    editor_style: String,
    /// What Tab inserts.
    tab_spaces: String,
    on_submit: Option<EventHandler<InputSubmission>>,
) -> Element {
    let Composer {
        text,
        mut scroll_top,
        mut selected_suggestion,
        mut suggestions_dismissed,
        error_marker,
        ..
    } = composer;
    let mut text = text;
    let line_count = text().matches('\n').count() + 1;
    let marker_span = error_marker().map(|(span, _)| span);
    let marker_message = error_marker().map(|(_, message)| message);
    let marked_segments = apply_error_marker(highlighted_spans(&text()), marker_span)
        .into_iter()
        .map(|(text, syntax, is_error)| (text, syntax_class(syntax), is_error));
    let gutter_offset = format!("transform: translateY(-{}px);", scroll_top());
    let key_suggestions = suggestions.clone();

    rsx! {
        div {
            class: "relative flex items-stretch gap-3 font-mono text-sm",
            div {
                class: "select-none overflow-hidden text-right text-fg-faint",
                style: "{gutter_offset} {editor_style}",
                for line in 1..=line_count {
                    div { "{line}" }
                }
            }
            div {
                class: "relative flex-1",
                div {
                    class: "pointer-events-none absolute inset-0 overflow-hidden whitespace-pre-wrap",
                    style: "{gutter_offset} {editor_style}",
                    for (text , class , is_error) in marked_segments {
                        span {
                            class: if is_error { format!("{class} underline decoration-error decoration-wavy") } else { class.to_string() },
                            title: if is_error { marker_message.clone() } else { None },
                            "{text}"
                        }
                    }
                }
                textarea {
                    id: "sql-editor",
                    rows: "{line_count}",
                    class: "w-full resize-none overflow-hidden whitespace-pre-wrap bg-transparent pr-9 leading-[1.6] text-transparent outline-none",
                    style: "caret-color: var(--color-fg); {editor_style}",
                    value: "{text}",
                    placeholder: "Write a SQL query...",
                    // SQL isn't prose — macOS's native spelling/autocorrect
                    // ("did you mean...?" bubbles, auto-capitalizing the
                    // first letter) just gets in the way here.
                    spellcheck: "false",
                    autocorrect: "off",
                    autocapitalize: "off",
                    oninput: move |event| composer.set_sql_text(event.value()),
                    onscroll: move |event| scroll_top.set(event.scroll_top()),
                    onblur: move |_| suggestions_dismissed.set(true),
                    onkeydown: move |event| {
                        let count = key_suggestions.len();
                        let Some(action) = sql_editor_action(&Keystroke::from_event(&event), count > 0) else {
                            return;
                        };
                        event.prevent_default();
                        match action {
                            KeyAction::NextSuggestion => {
                                selected_suggestion.set(next_index(selected_suggestion(), count));
                            }
                            KeyAction::PreviousSuggestion => {
                                selected_suggestion.set(previous_index(selected_suggestion(), count));
                            }
                            KeyAction::DismissSuggestions => suggestions_dismissed.set(true),
                            KeyAction::AcceptSuggestion => {
                                if let Some(choice) = key_suggestions.get(selected_suggestion() % count) {
                                    composer.accept_suggestion(choice);
                                }
                            }
                            KeyAction::Submit => composer.submit(on_submit),
                            KeyAction::ToggleExpanded => composer.toggle_expanded(),
                            // Appended at the end of the text rather than at
                            // the caret: Dioxus desktop has no Rust-side access
                            // to the textarea's caret position.
                            KeyAction::InsertTab => text.with_mut(|value| value.push_str(&tab_spaces)),
                        }
                    },
                }
                if !suggestions.is_empty() {
                    div {
                        // Anchored *above* the textarea (not `top-full`/below):
                        // the composer is docked to the bottom of the page, so a
                        // dropdown opening downward has nowhere to render and
                        // clips past the window's edge.
                        class: "absolute left-0 bottom-full z-10 mb-1 w-56 overflow-hidden rounded-[8px] border border-border bg-surface shadow-lg",
                        for (idx , suggestion) in suggestions.iter().cloned().enumerate() {
                            button {
                                r#type: "button",
                                class: suggestion_class(&suggestion, idx == selected_suggestion() % suggestions.len()),
                                onmousedown: move |event| event.prevent_default(),
                                onclick: move |_| composer.accept_suggestion(&suggestion),
                                "{suggestion}"
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A row of the suggestion list, colored as the word would be highlighted.
fn suggestion_class(suggestion: &str, highlighted: bool) -> String {
    let syntax_class = syntax_class(autocomplete::suggestion_syntax(suggestion));
    let background = if highlighted {
        "bg-accent/12"
    } else {
        "hover:bg-fg/5"
    };
    format!("block w-full px-3 py-1.5 text-left font-mono text-xs {syntax_class} {background}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestion_rows_follow_highlighting_and_selection() {
        assert_eq!(
            suggestion_class("SELECT", true),
            "block w-full px-3 py-1.5 text-left font-mono text-xs text-syntax-keyword bg-accent/12"
        );
        assert_eq!(
            suggestion_class("customers", false),
            "block w-full px-3 py-1.5 text-left font-mono text-xs text-fg hover:bg-fg/5"
        );
    }
}
