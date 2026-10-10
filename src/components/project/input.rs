use dioxus::prelude::*;

const SQL_KEYWORDS: &[&str] = &[
    "SELECT",
    "FROM",
    "WHERE",
    "INSERT",
    "INTO",
    "VALUES",
    "UPDATE",
    "SET",
    "DELETE",
    "JOIN",
    "INNER",
    "LEFT",
    "RIGHT",
    "OUTER",
    "ON",
    "AND",
    "OR",
    "NOT",
    "NULL",
    "AS",
    "GROUP",
    "BY",
    "ORDER",
    "LIMIT",
    "OFFSET",
    "DISTINCT",
    "HAVING",
    "UNION",
    "CASE",
    "WHEN",
    "THEN",
    "ELSE",
    "END",
    "IN",
    "EXISTS",
    "LIKE",
    "BETWEEN",
    "IS",
    "CREATE",
    "TABLE",
    "DROP",
    "ALTER",
    "INDEX",
    "DEFAULT",
    "PRIMARY",
    "KEY",
    "REFERENCES",
    "WITH",
];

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

const fn modifier_label(is_macos: bool) -> &'static str {
    if is_macos {
        "⌘"
    } else {
        "Ctrl"
    }
}

/// Splits `text` into runs that reconstruct it exactly when concatenated,
/// tagging each run as a SQL keyword (case-insensitive) or not, so the
/// backdrop can color keywords without altering the underlying text.
fn highlighted_segments(text: &str) -> Vec<(String, bool)> {
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut current_is_word = false;

    for ch in text.chars() {
        let is_word_char = ch.is_alphabetic();
        if !current.is_empty() && is_word_char != current_is_word {
            segments.push((std::mem::take(&mut current), current_is_word));
        }
        current_is_word = is_word_char;
        current.push(ch);
    }
    if !current.is_empty() {
        segments.push((current, current_is_word));
    }

    segments
        .into_iter()
        .map(|(text, is_word)| {
            let is_keyword = is_word
                && SQL_KEYWORDS
                    .iter()
                    .any(|keyword| keyword.eq_ignore_ascii_case(&text));
            (text, is_keyword)
        })
        .collect()
}

fn submit_current_input(
    mut input_value: Signal<String>,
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

    input_value.set(String::new());
}

#[component]
pub fn InputSection(on_submit: Option<EventHandler<InputSubmission>>) -> Element {
    let mut input_value = use_signal(String::new);
    let mut model = use_signal(|| InputModel::Sql);
    let mut scroll_top = use_signal(|| 0.0_f64);

    let modifier = modifier_label(cfg!(target_os = "macos"));
    let line_count = input_value().matches('\n').count() + 1;
    let segments = highlighted_segments(&input_value());
    let gutter_offset = format!("transform: translateY(-{}px);", scroll_top());

    rsx! {
        form {
            class: "flex flex-shrink-0 flex-col border-t border-border bg-surface",
            onsubmit: move |event| {
                event.prevent_default();
                submit_current_input(input_value, model(), on_submit);
            },
            div {
                class: "flex items-center gap-3 px-3 py-2",
                div {
                    id: "mode-pill",
                    class: "flex items-center gap-0.5 rounded-[6px] border border-border bg-bg p-0.5",
                    button {
                        r#type: "button",
                        class: if model() == InputModel::Sql { "rounded-[4px] bg-surface px-2.5 py-1 text-xs font-medium text-fg" } else { "rounded-[4px] px-2.5 py-1 text-xs text-fg-muted" },
                        onclick: move |_| model.set(InputModel::Sql),
                        "SQL"
                    }
                    button {
                        r#type: "button",
                        class: if model() == InputModel::Agent { "rounded-[4px] bg-surface px-2.5 py-1 text-xs font-medium text-fg" } else { "rounded-[4px] px-2.5 py-1 text-xs text-fg-muted" },
                        onclick: move |_| model.set(InputModel::Agent),
                        "Agent"
                    }
                }
                div { class: "flex-1 text-center text-xs text-fg-faint", "Active query" }
                button {
                    r#type: "submit",
                    aria_label: "Run query",
                    class: "flex items-center gap-1.5 rounded-[6px] border border-accent-border bg-accent px-3 py-1.5 text-xs font-medium text-bg transition hover:opacity-90",
                    "Run"
                    span { class: "font-mono text-[11px] opacity-70", "{modifier}⏎" }
                }
            }
            if model() == InputModel::Sql {
                div {
                    class: "flex max-h-40 items-stretch gap-3 overflow-hidden px-3 pb-3 font-mono text-sm",
                    div {
                        class: "select-none overflow-hidden text-right text-fg-faint",
                        style: "{gutter_offset}",
                        for line in 1..=line_count {
                            div { "{line}" }
                        }
                    }
                    div {
                        class: "relative flex-1",
                        div {
                            class: "pointer-events-none absolute inset-0 overflow-hidden whitespace-pre",
                            style: "{gutter_offset}",
                            for (text, is_keyword) in segments {
                                span {
                                    class: if is_keyword { "text-accent" } else { "text-fg" },
                                    "{text}"
                                }
                            }
                        }
                        textarea {
                            id: "sql-editor",
                            class: "h-full w-full resize-none overflow-auto whitespace-pre bg-transparent text-transparent outline-none",
                            style: "caret-color: var(--color-fg);",
                            value: "{input_value}",
                            placeholder: "Write a SQL query...",
                            oninput: move |event| input_value.set(event.value()),
                            onscroll: move |event| scroll_top.set(event.scroll_top()),
                            onkeydown: move |event| {
                                if event.key() == Key::Enter && (event.modifiers().meta() || event.modifiers().ctrl()) {
                                    event.prevent_default();
                                    submit_current_input(input_value, model(), on_submit);
                                }
                            },
                        }
                    }
                }
            } else {
                div {
                    class: "px-3 pb-3",
                    input {
                        r#type: "text",
                        value: input_value(),
                        placeholder: "Ask a follow-up…",
                        class: "w-full rounded-[6px] border border-border bg-bg px-3.5 py-2.5 font-sans text-sm text-fg outline-none transition placeholder:text-fg-faint focus:border-accent-border focus:ring-2 focus:ring-accent/10",
                        oninput: move |event| input_value.set(event.value()),
                    }
                }
            }
        }
    }
}
