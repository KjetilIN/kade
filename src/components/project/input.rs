use dioxus::prelude::*;

use crate::components::{
    modifier_label, HexagonMark, IconArrowUp, IconChevronDown, IconChevronUp, IconCodeBrackets,
};
use crate::sql::autocomplete;
use crate::sql::lexer::{self, TokenKind};
use crate::state::SettingsState;

const DEFAULT_SYNTAX_CLASS: &str = "text-fg";

// The minimized pill has no live text-measurement wired up, so "would this
// wrap past one line" is approximated with a character count instead of an
// actual DOM measurement (same class of best-effort approximation as e.g.
// the agent-run.yml screenshot step's fixed `sleep 6`).
const MINIMIZED_WRAP_THRESHOLD: usize = 60;

const DEFAULT_MODEL_LABEL: &str = "sonnet-4.5";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputModel {
    Sql,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputSubmission {
    pub value: String,
    pub model: InputModel,
}

const fn syntax_class(kind: TokenKind) -> &'static str {
    match kind {
        TokenKind::Keyword(_) => "text-syntax-keyword",
        TokenKind::StringLiteral => "text-syntax-string",
        TokenKind::IntegerLiteral | TokenKind::FloatLiteral => "text-syntax-number",
        TokenKind::Operator(_) | TokenKind::Punctuation(_) => "text-syntax-operator",
        TokenKind::LineComment | TokenKind::BlockComment => "text-syntax-comment",
        TokenKind::Identifier | TokenKind::QuotedIdentifier | TokenKind::Eof => {
            DEFAULT_SYNTAX_CLASS
        }
    }
}

/// Splits `text` into runs that reconstruct it exactly when concatenated,
/// each tagged with a syntax color class from the lexer's token stream.
/// Whitespace between tokens (the lexer doesn't emit tokens for it) is
/// re-inserted from the original text via each token's span. On a lex error
/// (an unrecognized character), the whole text is returned unstyled rather
/// than failing — tokenizing doesn't require valid grammar, but a genuinely
/// unknown character has no token to color.
fn highlighted_spans(text: &str) -> Vec<(String, &'static str)> {
    let Ok(tokens) = lexer::tokenize(text) else {
        return vec![(text.to_string(), DEFAULT_SYNTAX_CLASS)];
    };

    let mut spans = Vec::new();
    let mut cursor = 0;
    for token in &tokens {
        if token.kind == TokenKind::Eof {
            break;
        }
        if token.span.start > cursor {
            spans.push((
                text[cursor..token.span.start].to_string(),
                DEFAULT_SYNTAX_CLASS,
            ));
        }
        spans.push((token.text.clone(), syntax_class(token.kind)));
        cursor = token.span.end;
    }
    if cursor < text.len() {
        spans.push((text[cursor..].to_string(), DEFAULT_SYNTAX_CLASS));
    }
    spans
}

fn would_overflow_minimized_pill(text: &str) -> bool {
    text.chars().count() > MINIMIZED_WRAP_THRESHOLD
}

fn is_model_command(text: &str) -> bool {
    text.trim() == "/model"
}

/// The Model Picker overlay isn't specced yet (tracked as a separate future
/// issue) — clicking the model chip or typing `/model` is wired up to this
/// intentional no-op placeholder so the composer's affordances exist ahead
/// of the overlay itself.
const fn open_model_picker() {}

fn submit_current_input(
    mut input_value: Signal<String>,
    mut is_expanded: Signal<bool>,
    model: InputModel,
    on_submit: Option<EventHandler<InputSubmission>>,
) {
    let value = input_value().trim().to_string();
    if value.is_empty() {
        return;
    }

    if let Some(handler) = on_submit.as_ref() {
        handler.call(InputSubmission { value, model });
    }

    // Agent mode clears so a follow-up starts fresh; SQL mode keeps the
    // query visible so re-expanding shows it ready to tweak and re-run.
    if model == InputModel::Agent {
        input_value.set(String::new());
    }
    is_expanded.set(false);
}

/// Replaces the word currently being completed (see
/// `autocomplete::current_word`) with `suggestion`, plus a trailing space so
/// the completed word no longer re-matches itself as a fresh partial word.
fn accept_suggestion(mut input_value: Signal<String>, suggestion: &str) {
    input_value.with_mut(|value| {
        let word_len = autocomplete::current_word(value).len();
        value.truncate(value.len() - word_len);
        value.push_str(suggestion);
        value.push(' ');
    });
}

const fn next_suggestion_index(current: usize, len: usize) -> usize {
    if len == 0 {
        0
    } else {
        (current + 1) % len
    }
}

const fn prev_suggestion_index(current: usize, len: usize) -> usize {
    if len == 0 {
        0
    } else {
        (current + len - 1) % len
    }
}

const fn expanded_mode_button_class(active: bool) -> &'static str {
    if active {
        "flex h-6 w-6 items-center justify-center rounded-[6px] border border-accent-border bg-accent text-bg transition"
    } else {
        "flex h-6 w-6 items-center justify-center rounded-[6px] border border-border bg-surface text-fg-faint transition"
    }
}

const fn minimized_mode_button_class(active: bool) -> &'static str {
    if active {
        "flex h-[22px] w-[22px] items-center justify-center rounded-full bg-accent text-bg transition"
    } else {
        "flex h-[22px] w-[22px] items-center justify-center rounded-full text-fg-faint transition hover:bg-fg/5"
    }
}

#[component]
pub fn InputSection(
    on_submit: Option<EventHandler<InputSubmission>>,
    insert_request: Signal<Option<String>>,
) -> Element {
    let mut input_value = use_signal(String::new);
    let mut model = use_signal(|| InputModel::Sql);
    let mut scroll_top = use_signal(|| 0.0_f64);
    let mut is_expanded = use_signal(|| true);
    let mut selected_suggestion = use_signal(|| 0_usize);
    let mut suggestions_dismissed = use_signal(|| false);
    let settings = use_context::<Signal<SettingsState>>();

    // Clicking a table/column in the schema browser (#85) requests an
    // insert via this signal rather than a direct caret-position splice —
    // Dioxus desktop has no Rust-side access to the textarea's cursor
    // (only reachable via a `document::eval` JS round-trip, not used
    // anywhere else in this app), so the identifier is appended at the end
    // of the current text instead, same tradeoff already made for #107's
    // tab-width indent.
    let mut insert_request = insert_request;
    use_effect(move || {
        let Some(text) = insert_request() else {
            return;
        };
        input_value.with_mut(|value| {
            if !value.is_empty() && !value.ends_with(char::is_whitespace) {
                value.push(' ');
            }
            value.push_str(&text);
        });
        model.set(InputModel::Sql);
        is_expanded.set(true);
        insert_request.set(None);
    });

    let modifier = modifier_label(cfg!(target_os = "macos"));
    let line_count = input_value().matches('\n').count() + 1;
    let segments = highlighted_spans(&input_value());
    let gutter_offset = format!("transform: translateY(-{}px);", scroll_top());
    let has_text = !input_value().trim().is_empty();
    let editor_style = settings.read().editor_style();
    let tab_spaces = " ".repeat(usize::from(settings.read().tab_width));
    let suggestions = if suggestions_dismissed() {
        Vec::new()
    } else {
        autocomplete::keyword_and_function_suggestions(autocomplete::current_word(&input_value()))
    };

    rsx! {
        form {
            class: "flex flex-shrink-0 flex-col border-t border-border bg-surface p-3",
            onsubmit: move |event| {
                event.prevent_default();
                submit_current_input(input_value, is_expanded, model(), on_submit);
            },
            if is_expanded() {
                div {
                    class: "relative flex flex-col gap-2 rounded-[9px] border border-accent-border bg-bg p-[9px_11px]",
                    button {
                        r#type: "button",
                        aria_label: "Minimize",
                        class: "absolute right-2 top-2 flex h-5 w-5 items-center justify-center rounded-[4px] text-fg-faint transition hover:bg-fg/5",
                        onclick: move |_| is_expanded.set(false),
                        IconChevronDown { class: "h-4 w-4" }
                    }
                    div {
                        class: "flex items-center gap-2 pr-7",
                        div {
                            class: "flex items-center gap-2",
                            button {
                                r#type: "button",
                                aria_label: "SQL mode",
                                class: expanded_mode_button_class(model() == InputModel::Sql),
                                onclick: move |_| model.set(InputModel::Sql),
                                IconCodeBrackets { class: "h-3.5 w-3.5" }
                            }
                            button {
                                r#type: "button",
                                aria_label: "Agent mode",
                                class: expanded_mode_button_class(model() == InputModel::Agent),
                                onclick: move |_| model.set(InputModel::Agent),
                                HexagonMark { class: "h-3.5 w-3.5" }
                            }
                        }
                        div { class: "h-3.5 w-px bg-border" }
                        button {
                            r#type: "button",
                            class: "flex items-center gap-1.5 font-mono text-[10.5px] text-fg-faint",
                            onclick: move |_| open_model_picker(),
                            span { class: "h-1.5 w-1.5 rounded-full bg-accent" }
                            "{DEFAULT_MODEL_LABEL}"
                        }
                    }
                    if model() == InputModel::Sql {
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
                                    for (text, class) in segments {
                                        span { class, "{text}" }
                                    }
                                }
                                textarea {
                                    id: "sql-editor",
                                    rows: "{line_count}",
                                    class: "w-full resize-none overflow-hidden whitespace-pre-wrap bg-transparent pr-9 leading-[1.6] text-transparent outline-none",
                                    style: "caret-color: var(--color-fg); {editor_style}",
                                    value: "{input_value}",
                                    placeholder: "Write a SQL query...",
                                    oninput: move |event| {
                                        let value = event.value();
                                        if is_model_command(&value) {
                                            open_model_picker();
                                        }
                                        input_value.set(value);
                                        selected_suggestion.set(0);
                                        suggestions_dismissed.set(false);
                                    },
                                    onscroll: move |event| scroll_top.set(event.scroll_top()),
                                    onblur: move |_| suggestions_dismissed.set(true),
                                    onkeydown: {
                                        let suggestions = suggestions.clone();
                                        move |event| {
                                        let modifier_held = event.modifiers().meta() || event.modifiers().ctrl();
                                        let is_e = matches!(event.key(), Key::Character(ref c) if c.eq_ignore_ascii_case("e"));
                                        let has_suggestions = !suggestions.is_empty();
                                        if has_suggestions && event.key() == Key::ArrowDown {
                                            event.prevent_default();
                                            selected_suggestion
                                                .set(next_suggestion_index(selected_suggestion(), suggestions.len()));
                                        } else if has_suggestions && event.key() == Key::ArrowUp {
                                            event.prevent_default();
                                            selected_suggestion
                                                .set(prev_suggestion_index(selected_suggestion(), suggestions.len()));
                                        } else if has_suggestions && event.key() == Key::Escape {
                                            event.prevent_default();
                                            suggestions_dismissed.set(true);
                                        } else if has_suggestions
                                            && !modifier_held
                                            && matches!(event.key(), Key::Enter | Key::Tab)
                                        {
                                            event.prevent_default();
                                            if let Some(choice) = suggestions.get(selected_suggestion() % suggestions.len())
                                            {
                                                accept_suggestion(input_value, choice);
                                            }
                                        } else if event.key() == Key::Enter && modifier_held {
                                            event.prevent_default();
                                            submit_current_input(input_value, is_expanded, model(), on_submit);
                                        } else if modifier_held && is_e {
                                            event.prevent_default();
                                            is_expanded.set(!is_expanded());
                                        } else if event.key() == Key::Tab {
                                            // Appends at the end of the text rather than at the
                                            // cursor: Dioxus desktop has no Rust-side access to the
                                            // textarea's caret position (only reachable via a JS
                                            // eval round-trip, not used anywhere else in this app).
                                            event.prevent_default();
                                            input_value.with_mut(|value| value.push_str(&tab_spaces));
                                        }
                                        }
                                    },
                                }
                                if !suggestions.is_empty() {
                                    div {
                                        class: "absolute left-0 top-full z-10 mt-1 w-56 overflow-hidden rounded-[8px] border border-border bg-surface shadow-lg",
                                        for (idx , suggestion) in suggestions.iter().copied().enumerate() {
                                            button {
                                                r#type: "button",
                                                class: if idx == selected_suggestion() % suggestions.len() {
                                                    "block w-full px-3 py-1.5 text-left font-mono text-xs bg-accent/12 text-fg"
                                                } else {
                                                    "block w-full px-3 py-1.5 text-left font-mono text-xs text-fg-muted hover:bg-fg/5"
                                                },
                                                onmousedown: move |event| event.prevent_default(),
                                                onclick: move |_| accept_suggestion(input_value, suggestion),
                                                "{suggestion}"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        div {
                            class: "relative",
                            input {
                                r#type: "text",
                                value: input_value(),
                                placeholder: "Ask a follow-up…",
                                class: "w-full bg-transparent pr-9 font-sans text-sm text-fg outline-none placeholder:text-fg-faint",
                                oninput: move |event| {
                                    let value = event.value();
                                    if is_model_command(&value) {
                                        open_model_picker();
                                    }
                                    input_value.set(value);
                                },
                                onkeydown: move |event| {
                                    let modifier_held = event.modifiers().meta() || event.modifiers().ctrl();
                                    let is_e = matches!(event.key(), Key::Character(ref c) if c.eq_ignore_ascii_case("e"));
                                    if event.key() == Key::Enter && modifier_held {
                                        event.prevent_default();
                                        submit_current_input(input_value, is_expanded, model(), on_submit);
                                    } else if modifier_held && is_e {
                                        event.prevent_default();
                                        is_expanded.set(!is_expanded());
                                    }
                                },
                            }
                        }
                    }
                    button {
                        r#type: "submit",
                        aria_label: "Run query",
                        class: "absolute bottom-[11px] right-[11px] flex h-7 w-7 items-center justify-center rounded-full bg-accent text-bg transition hover:opacity-90",
                        IconArrowUp { class: "h-3.5 w-3.5" }
                    }
                }
            } else {
                div {
                    class: "flex h-9 items-center gap-2 rounded-full border border-border bg-bg px-[7px] py-[6px]",
                    div {
                        class: "flex items-center gap-1",
                        button {
                            r#type: "button",
                            aria_label: "SQL mode",
                            class: minimized_mode_button_class(model() == InputModel::Sql),
                            onclick: move |_| model.set(InputModel::Sql),
                            IconCodeBrackets { class: "h-3.5 w-3.5" }
                        }
                        button {
                            r#type: "button",
                            aria_label: "Agent mode",
                            class: minimized_mode_button_class(model() == InputModel::Agent),
                            onclick: move |_| model.set(InputModel::Agent),
                            HexagonMark { class: "h-3.5 w-3.5" }
                        }
                    }
                    button {
                        r#type: "button",
                        title: "{DEFAULT_MODEL_LABEL}",
                        aria_label: "Model: {DEFAULT_MODEL_LABEL}",
                        class: "flex h-[22px] w-[22px] flex-shrink-0 items-center justify-center",
                        onclick: move |_| open_model_picker(),
                        span { class: "h-1.5 w-1.5 rounded-full bg-accent" }
                    }
                    input {
                        r#type: "text",
                        value: input_value(),
                        placeholder: "Ask kade or write SQL…",
                        class: "min-w-0 flex-1 cursor-text overflow-hidden text-ellipsis whitespace-nowrap bg-transparent font-mono text-xs text-fg outline-none placeholder:text-fg-faint",
                        onclick: move |_| is_expanded.set(true),
                        oninput: move |event| {
                            let value = event.value();
                            let model_command = is_model_command(&value);
                            let overflow = would_overflow_minimized_pill(&value);
                            input_value.set(value);
                            if model_command {
                                open_model_picker();
                            }
                            if model_command || overflow {
                                is_expanded.set(true);
                            }
                        },
                        onkeydown: move |event| {
                            let modifier_held = event.modifiers().meta() || event.modifiers().ctrl();
                            let is_e = matches!(event.key(), Key::Character(ref c) if c.eq_ignore_ascii_case("e"));
                            if event.key() == Key::Enter && modifier_held {
                                event.prevent_default();
                                submit_current_input(input_value, is_expanded, model(), on_submit);
                            } else if modifier_held && is_e {
                                event.prevent_default();
                                is_expanded.set(!is_expanded());
                            }
                        },
                    }
                    if has_text {
                        button {
                            r#type: "submit",
                            aria_label: "Run query",
                            class: "flex h-[26px] w-[26px] flex-shrink-0 items-center justify-center rounded-full bg-accent text-bg transition hover:opacity-90",
                            IconArrowUp { class: "h-3 w-3" }
                        }
                    } else {
                        span {
                            class: "flex-shrink-0 rounded-[4px] border border-border bg-surface px-1.5 py-0.5 font-mono text-[10px] text-fg-faint",
                            "{modifier}E"
                        }
                    }
                    button {
                        r#type: "button",
                        aria_label: "Expand",
                        class: "flex h-[22px] w-[22px] flex-shrink-0 items-center justify-center rounded-full text-fg-faint transition hover:bg-fg/5",
                        onclick: move |_| is_expanded.set(true),
                        IconChevronUp { class: "h-3.5 w-3.5" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overflow_threshold_allows_exactly_the_limit() {
        let text = "a".repeat(MINIMIZED_WRAP_THRESHOLD);
        assert!(!would_overflow_minimized_pill(&text));
    }

    #[test]
    fn overflow_threshold_trips_one_past_the_limit() {
        let text = "a".repeat(MINIMIZED_WRAP_THRESHOLD + 1);
        assert!(would_overflow_minimized_pill(&text));
    }

    #[test]
    fn model_command_matches_trimmed_exact_text() {
        assert!(is_model_command("/model"));
        assert!(is_model_command("  /model  "));
    }

    #[test]
    fn model_command_rejects_other_text() {
        assert!(!is_model_command("/models"));
        assert!(!is_model_command("SELECT /model"));
        assert!(!is_model_command(""));
    }

    #[test]
    fn highlighted_spans_reconstruct_the_original_text_exactly() {
        let text = "SELECT  id FROM users -- trailing";
        let spans = highlighted_spans(text);
        let reconstructed: String = spans.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(reconstructed, text);
    }

    #[test]
    fn highlighted_spans_color_keyword_string_and_comment() {
        let spans = highlighted_spans("SELECT 'x' -- c");
        assert_eq!(spans[0], ("SELECT".to_string(), "text-syntax-keyword"));
        assert!(spans
            .iter()
            .any(|(t, class)| t == "'x'" && *class == "text-syntax-string"));
        assert!(spans
            .iter()
            .any(|(t, class)| t == "-- c" && *class == "text-syntax-comment"));
    }

    #[test]
    fn highlighted_spans_degrade_to_plain_text_on_lex_error() {
        let text = "SELECT @foo";
        let spans = highlighted_spans(text);
        assert_eq!(spans, vec![(text.to_string(), DEFAULT_SYNTAX_CLASS)]);
    }
}
