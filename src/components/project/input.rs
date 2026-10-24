use dioxus::prelude::*;

use crate::components::{
    modifier_label, Button, ButtonVariant, HexagonMark, IconArrowUp, IconChevronDown,
    IconChevronUp, IconCodeBrackets, IconStop, Spinner,
};
use std::time::Duration;

use super::model_picker::{focus_input_at_end, ModelPicker, SlashCommandText, AGENT_INPUT_ID};
use super::notice_banner::notice_icon;
use crate::agent::commands::{self, is_command, parse_slash_command, CommandOutcome, SlashCommand};
use crate::agent::core::{missing_key_message, KadeAgentProvider};
use crate::agent::message::NoticeTier;
use crate::agent::message::SelectionContext;
use crate::agent::models::ModelRef;
use crate::agent::transcript::TurnState;
use crate::components::{use_toast, ModelPickerRequest};
use crate::db::schema::SchemaSnapshot;
use crate::sql::autocomplete;
use crate::sql::highlight::{apply_error_marker, highlighted_spans};
use crate::sql::lexer::{self, Span};
use crate::sql::parser;
use crate::state::SettingsState;

/// How long to wait after the last keystroke before re-parsing (#79) — the
/// parser runs on a debounce, not on every keystroke, to avoid redoing it
/// dozens of times while the user is still typing.
const PARSE_DEBOUNCE: Duration = Duration::from_millis(400);

// The minimized pill has no live text-measurement wired up, so "would this
// wrap past one line" is approximated with a character count instead of an
// actual DOM measurement (same class of best-effort approximation as e.g.
// the agent-run.yml screenshot step's fixed `sleep 6`).
const MINIMIZED_WRAP_THRESHOLD: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputModel {
    Sql,
    Agent,
}

/// Why the agent input can't take a message right now. SQL mode is never
/// locked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum AgentLock {
    #[default]
    Open,
    /// A turn is running; `action` is what it's doing.
    Working {
        action: String,
    },
    AwaitingApproval,
    /// The selected model's provider has no API key, so a message could
    /// only fail.
    MissingKey(KadeAgentProvider),
}

impl AgentLock {
    /// `missing_key` is the selected model's provider when it has no key.
    pub fn new(state: &TurnState, missing_key: Option<KadeAgentProvider>) -> Self {
        match state {
            TurnState::Running { action } => Self::Working {
                action: action.clone(),
            },
            TurnState::AwaitingApproval => Self::AwaitingApproval,
            TurnState::Idle | TurnState::Failed => missing_key.map_or(Self::Open, Self::MissingKey),
        }
    }
}

fn lock_message(lock: &AgentLock) -> String {
    match lock {
        AgentLock::Working { .. } => {
            "Agent is working — new messages are disabled until it finishes".to_string()
        }
        AgentLock::AwaitingApproval => "Waiting on your approval above".to_string(),
        AgentLock::MissingKey(provider) => missing_key_message(*provider),
        AgentLock::Open => String::new(),
    }
}

/// What replaces the agent input while it's locked. `compact` is the
/// minimized pill's one-line version.
fn render_agent_lock(
    lock: &AgentLock,
    compact: bool,
    on_open_settings: EventHandler<KadeAgentProvider>,
) -> Element {
    let message = lock_message(lock);
    match lock {
        AgentLock::Open => rsx! {},
        AgentLock::MissingKey(provider) => {
            let provider = *provider;
            rsx! {
                div {
                    id: "agent-missing-key",
                    role: "alert",
                    class: if compact { "flex min-w-0 flex-1 items-center gap-2 text-xs text-fg" } else { "flex items-center gap-2.5 rounded-lg border border-error-border px-3 py-2 text-[13px] text-fg" },
                    {notice_icon(NoticeTier::Alert)}
                    span { class: "min-w-0 flex-1 truncate", "{message}" }
                    Button {
                        variant: ButtonVariant::Primary,
                        button_type: "button",
                        disabled: false,
                        small: true,
                        onclick: move |_| on_open_settings.call(provider),
                        "Open Settings"
                    }
                }
            }
        }
        AgentLock::Working { action } => rsx! {
            div {
                id: "agent-working",
                role: "status",
                class: if compact { "flex min-w-0 flex-1 items-center gap-2 text-xs" } else { "flex items-center gap-2.5 pr-9" },
                Spinner { class: "h-3.5 w-3.5" }
                if compact {
                    span { class: "animate-shimmer truncate", "{action}" }
                } else {
                    div { class: "flex min-w-0 flex-col",
                        span { class: "animate-shimmer w-fit text-[13px]", "{action}" }
                        span { class: "truncate text-xs text-fg-faint", "{message}" }
                    }
                }
            }
        },
        AgentLock::AwaitingApproval => rsx! {
            div {
                id: "agent-awaiting-approval",
                role: "status",
                class: if compact { "flex min-w-0 flex-1 items-center gap-2 text-xs text-fg-muted" } else { "flex items-center gap-2.5 py-1 text-[13px] text-fg-muted" },
                span { class: "h-2 w-2 flex-none rounded-full bg-accent" }
                span { class: "truncate", "{message}" }
            }
        },
    }
}

const STOP_BUTTON_CLASS: &str = "flex items-center justify-center rounded-[6px] border border-accent-border text-error-text transition hover:bg-fg/5";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputSubmission {
    pub value: String,
    pub model: InputModel,
}

/// Parses `text` and, if it doesn't parse cleanly, returns the error's span
/// and message for the inline marker (#79). `None` both when it parses and
/// when it doesn't even tokenize (a lex error is a separate concern from
/// this issue, which is specifically about the parser's errors).
fn parse_error_marker(text: &str) -> Option<(Span, String)> {
    let tokens = lexer::tokenize(text).ok()?;
    let error = parser::parse(&tokens).err()?;
    Some((error.span, error.message))
}

/// Clears any existing marker immediately (so a stale one never lingers past
/// an edit that already changed the text) and schedules a debounced
/// re-parse; a newer call's `generation` makes an in-flight older one a
/// no-op when it eventually wakes up.
fn schedule_parse_check(
    text: String,
    mut parse_generation: Signal<u64>,
    mut error_marker: Signal<Option<(Span, String)>>,
) {
    let generation = parse_generation() + 1;
    parse_generation.set(generation);
    error_marker.set(None);
    spawn(async move {
        tokio::time::sleep(PARSE_DEBOUNCE).await;
        if parse_generation() != generation {
            return;
        }
        error_marker.set(parse_error_marker(&text));
    });
}

fn would_overflow_minimized_pill(text: &str) -> bool {
    text.chars().count() > MINIMIZED_WRAP_THRESHOLD
}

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

pub(super) const fn next_suggestion_index(current: usize, len: usize) -> usize {
    if len == 0 {
        0
    } else {
        (current + 1) % len
    }
}

pub(super) const fn prev_suggestion_index(current: usize, len: usize) -> usize {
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
    schema: Option<SchemaSnapshot>,
    /// Applies in Agent mode only.
    #[props(default)]
    agent_lock: AgentLock,
    on_agent_stop: Option<EventHandler<()>>,
    on_open_settings: Option<EventHandler<KadeAgentProvider>>,
    /// A draft for the agent from the diagram's "Custom…" (#212): replaces
    /// the text and switches to Agent mode.
    #[props(default)]
    agent_draft: Option<Signal<Option<String>>>,
    /// Diagram tables attached to the next agent message, shown as a chip.
    #[props(default)]
    attachment: Option<Signal<Option<SelectionContext>>>,
) -> Element {
    let on_agent_stop = on_agent_stop.unwrap_or_default();
    let on_open_settings = on_open_settings.unwrap_or_default();
    let mut input_value = use_signal(String::new);
    let mut model = use_signal(|| InputModel::Sql);
    let mut scroll_top = use_signal(|| 0.0_f64);
    let mut is_expanded = use_signal(|| true);
    let mut selected_suggestion = use_signal(|| 0_usize);
    let mut suggestions_dismissed = use_signal(|| false);
    let error_marker = use_signal(|| None::<(Span, String)>);
    let parse_generation = use_signal(|| 0_u64);
    let mut settings = use_context::<Signal<SettingsState>>();
    let mut toast = use_toast();
    let mut picker_open = use_signal(|| false);

    // Agent mode only: SQL text never starts a slash command.
    let mut open_model_picker = move || {
        if *model.peek() != InputModel::Agent {
            return;
        }
        if !is_command(&input_value.peek(), SlashCommand::Model) {
            input_value.set(format!("/{} ", SlashCommand::Model.name()));
        }
        is_expanded.set(true);
        picker_open.set(true);
    };

    // Runs kade's (stubbed) slash-command handling for agent text as it's typed.
    let mut run_slash_command = move |text: &str| {
        if let Some(parsed) = parse_slash_command(text) {
            match commands::handle(parsed.command) {
                CommandOutcome::OpenModelPicker => open_model_picker(),
                // Runs on submit instead (see the project page), not while typing.
                CommandOutcome::ClearConversation => {}
            }
        }
    };

    let close_model_picker = move |()| {
        picker_open.set(false);
        focus_input_at_end(AGENT_INPUT_ID);
    };

    let select_model = move |model: ModelRef| {
        // The picker only offers models whose provider has a key.
        settings.with_mut(|settings| settings.set_selected_model(&model));
        if let Err(error) = settings.read().save() {
            toast.warning(format!("Could not save settings: {error}"));
        }
        input_value.set(String::new());
        picker_open.set(false);
        focus_input_at_end(AGENT_INPUT_ID);
    };

    // The `SwitchModel` hotkey bumps this from the app root's dispatcher.
    let model_picker_request = use_context::<ModelPickerRequest>().0;
    let mut last_model_picker_request = use_signal(|| *model_picker_request.peek());
    use_effect(move || {
        let request = model_picker_request();
        if request != *last_model_picker_request.peek() {
            last_model_picker_request.set(request);
            open_model_picker();
        }
    });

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
        schedule_parse_check(input_value(), parse_generation, error_marker);
    });

    use_effect(move || {
        let Some(mut agent_draft) = agent_draft else {
            return;
        };
        let Some(text) = agent_draft() else {
            return;
        };
        input_value.set(text);
        model.set(InputModel::Agent);
        is_expanded.set(true);
        agent_draft.set(None);
        focus_input_at_end(AGENT_INPUT_ID);
    });
    let attached =
        attachment.and_then(|attachment| attachment().map(|context| context.tables.len()));

    let modifier = modifier_label(cfg!(target_os = "macos"));
    let line_count = input_value().matches('\n').count() + 1;
    let marker_span = error_marker().map(|(span, _)| span);
    let marker_message = error_marker().map(|(_, message)| message);
    // Unmarked (plain) spans feed the minimized pill, which doesn't surface
    // parse-error markers; the expanded editor's overlay uses the marked
    // version derived from the same spans below.
    let segments = highlighted_spans(&input_value());
    let marked_segments = apply_error_marker(segments.clone(), marker_span);
    let gutter_offset = format!("transform: translateY(-{}px);", scroll_top());
    let has_text = !input_value().trim().is_empty();
    let editor_style = settings.read().editor_style();
    let tab_spaces = " ".repeat(usize::from(settings.read().tab_width));
    let selected = settings.read().selected();
    let selected_model = selected.id.clone();
    let has_command = parse_slash_command(&input_value()).is_some();
    let locked = model() == InputModel::Agent && agent_lock != AgentLock::Open;
    let working = model() == InputModel::Agent && matches!(agent_lock, AgentLock::Working { .. });
    let suggestions = if suggestions_dismissed() {
        Vec::new()
    } else {
        autocomplete::suggestions(&input_value(), schema.as_ref())
    };

    rsx! {
        if picker_open() {
            ModelPicker {
                query: input_value,
                selected,
                on_select: select_model,
                on_close: close_model_picker,
                on_open_settings: move |provider| {
                    input_value.set(String::new());
                    picker_open.set(false);
                    on_open_settings.call(provider);
                },
            }
        }
        form {
            class: "flex flex-shrink-0 flex-col border-t border-border bg-surface p-3",
            onsubmit: move |event| {
                event.prevent_default();
                // Blocked, not queued: nothing is sent while the agent is locked.
                if !locked {
                    submit_current_input(input_value, is_expanded, model(), on_submit);
                }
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
                    if let (Some(count), InputModel::Agent) = (attached, model()) {
                        div {
                            id: "composer-attachment",
                            class: "flex w-fit items-center gap-1.5 rounded-full border border-accent-border px-2 py-0.5 text-[11px] text-accent",
                            if count == 1 { "1 table attached from the diagram" } else { "{count} tables attached from the diagram" }
                            button {
                                r#type: "button",
                                aria_label: "Remove attached tables",
                                class: "text-fg-faint hover:text-fg",
                                onclick: move |_| {
                                    if let Some(mut attachment) = attachment {
                                        attachment.set(None);
                                    }
                                },
                                "✕"
                            }
                        }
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
                            "{selected_model}"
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
                                    value: "{input_value}",
                                    placeholder: "Write a SQL query...",
                                    // SQL isn't prose — macOS's native spelling/autocorrect
                                    // ("did you mean...?" bubbles, auto-capitalizing the
                                    // first letter) just gets in the way here.
                                    spellcheck: "false",
                                    autocorrect: "off",
                                    autocapitalize: "off",
                                    oninput: move |event| {
                                        let value = event.value();
                                        input_value.set(value.clone());
                                        selected_suggestion.set(0);
                                        suggestions_dismissed.set(false);
                                        schedule_parse_check(value, parse_generation, error_marker);
                                    },
                                    onscroll: move |event| scroll_top.set(event.scroll_top()),
                                    onblur: move |_| suggestions_dismissed.set(true),
                                    onkeydown: {
                                        move |event| {
                                        let modifier_held = event.modifiers().meta() || event.modifiers().ctrl();
                                        let shift_held = event.modifiers().shift();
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
                                            && !shift_held
                                            && matches!(event.key(), Key::Enter | Key::Tab)
                                        {
                                            event.prevent_default();
                                            if let Some(choice) = suggestions.get(selected_suggestion() % suggestions.len())
                                            {
                                                accept_suggestion(input_value, choice);
                                            }
                                        } else if event.key() == Key::Enter && !shift_held {
                                            // Plain Enter (or Ctrl/Cmd+Enter) submits; Shift+Enter
                                            // is left unhandled so the textarea's own default
                                            // behavior inserts a newline instead.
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
                                        // Anchored *above* the textarea (not `top-full`/below):
                                        // the composer is docked to the bottom of the page, so a
                                        // dropdown opening downward has nowhere to render and
                                        // clips past the window's edge.
                                        class: "absolute left-0 bottom-full z-10 mb-1 w-56 overflow-hidden rounded-[8px] border border-border bg-surface shadow-lg",
                                        for (idx , suggestion) in suggestions.iter().cloned().enumerate() {
                                            button {
                                                r#type: "button",
                                                class: {
                                                    let syntax_class = autocomplete::suggestion_class(&suggestion);
                                                    let background = if idx == selected_suggestion() % suggestions.len() {
                                                        "bg-accent/12"
                                                    } else {
                                                        "hover:bg-fg/5"
                                                    };
                                                    format!("block w-full px-3 py-1.5 text-left font-mono text-xs {syntax_class} {background}")
                                                },
                                                onmousedown: move |event| event.prevent_default(),
                                                onclick: move |_| accept_suggestion(input_value, &suggestion),
                                                "{suggestion}"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else if locked {
                        {render_agent_lock(&agent_lock, false, on_open_settings)}
                    } else {
                        div {
                            class: "relative font-sans text-sm",
                            if has_command {
                                div {
                                    class: "pointer-events-none absolute inset-0 flex items-center overflow-hidden whitespace-pre pr-9",
                                    SlashCommandText { text: input_value() }
                                }
                            }
                            input {
                                id: AGENT_INPUT_ID,
                                r#type: "text",
                                value: input_value(),
                                placeholder: "Ask a follow-up…",
                                class: if has_command {
                                    "w-full bg-transparent pr-9 text-transparent outline-none placeholder:text-fg-faint"
                                } else {
                                    "w-full bg-transparent pr-9 text-fg outline-none placeholder:text-fg-faint"
                                },
                                style: "caret-color: var(--color-fg);",
                                oninput: move |event| {
                                    let value = event.value();
                                    input_value.set(value.clone());
                                    run_slash_command(&value);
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
                    if working {
                        button {
                            r#type: "button",
                            aria_label: "Stop agent",
                            class: "absolute bottom-[11px] right-[11px] h-7 w-7 {STOP_BUTTON_CLASS}",
                            onclick: move |_| on_agent_stop.call(()),
                            IconStop { class: "h-3 w-3" }
                        }
                    } else if !locked {
                        button {
                            r#type: "submit",
                            aria_label: "Run query",
                            class: "absolute bottom-[11px] right-[11px] flex h-7 w-7 items-center justify-center rounded-full bg-accent text-bg transition hover:opacity-90",
                            IconArrowUp { class: "h-3.5 w-3.5" }
                        }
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
                        title: "{selected_model}",
                        aria_label: "Model: {selected_model}",
                        class: "flex h-[22px] w-[22px] flex-shrink-0 items-center justify-center",
                        onclick: move |_| open_model_picker(),
                        span { class: "h-1.5 w-1.5 rounded-full bg-accent" }
                    }
                    if model() == InputModel::Sql {
                        div {
                            class: "relative min-w-0 flex-1",
                            div {
                                class: "pointer-events-none absolute inset-0 flex items-center overflow-hidden",
                                div {
                                    class: "overflow-hidden whitespace-nowrap text-ellipsis font-mono text-xs",
                                    for (text, class) in segments {
                                        span { class, "{text}" }
                                    }
                                }
                            }
                            input {
                                r#type: "text",
                                value: input_value(),
                                placeholder: "Ask kade or write SQL…",
                                class: "w-full cursor-text overflow-hidden text-ellipsis whitespace-nowrap bg-transparent font-mono text-xs text-transparent outline-none placeholder:text-fg-faint",
                                style: "caret-color: var(--color-fg);",
                                onclick: move |_| is_expanded.set(true),
                                oninput: move |event| {
                                    let value = event.value();
                                    let overflow = would_overflow_minimized_pill(&value);
                                    input_value.set(value);
                                    if overflow {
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
                        }
                    } else if locked {
                        {render_agent_lock(&agent_lock, true, on_open_settings)}
                    } else {
                        div {
                            class: "relative min-w-0 flex-1 font-mono text-xs",
                            if has_command {
                                div {
                                    class: "pointer-events-none absolute inset-0 flex items-center overflow-hidden whitespace-pre",
                                    SlashCommandText { text: input_value() }
                                }
                            }
                            input {
                                r#type: "text",
                                value: input_value(),
                                placeholder: "Ask kade or write SQL…",
                                class: if has_command {
                                    "w-full cursor-text overflow-hidden text-ellipsis whitespace-nowrap bg-transparent text-transparent outline-none placeholder:text-fg-faint"
                                } else {
                                    "w-full cursor-text overflow-hidden text-ellipsis whitespace-nowrap bg-transparent text-fg outline-none placeholder:text-fg-faint"
                                },
                                style: "caret-color: var(--color-fg);",
                                onclick: move |_| is_expanded.set(true),
                                oninput: move |event| {
                                    let value = event.value();
                                    let overflow = would_overflow_minimized_pill(&value);
                                    input_value.set(value.clone());
                                    run_slash_command(&value);
                                    if overflow {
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
                        }
                    }
                    if working {
                        button {
                            r#type: "button",
                            aria_label: "Stop agent",
                            class: "h-[26px] w-[26px] flex-shrink-0 {STOP_BUTTON_CLASS}",
                            onclick: move |_| on_agent_stop.call(()),
                            IconStop { class: "h-3 w-3" }
                        }
                    } else if has_text && !locked {
                        button {
                            r#type: "submit",
                            aria_label: "Run query",
                            class: "flex h-[26px] w-[26px] flex-shrink-0 items-center justify-center rounded-full bg-accent text-bg transition hover:opacity-90",
                            IconArrowUp { class: "h-3 w-3" }
                        }
                    } else if !locked {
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
    fn the_agent_lock_follows_the_turn_and_the_key() {
        let running = TurnState::Running {
            action: "Running read_schema…".into(),
        };
        assert_eq!(
            AgentLock::new(&running, Some(KadeAgentProvider::Anthropic)),
            AgentLock::Working {
                action: "Running read_schema…".into()
            }
        );
        assert_eq!(
            AgentLock::new(&TurnState::AwaitingApproval, None),
            AgentLock::AwaitingApproval
        );
        let go = KadeAgentProvider::OpenCodeGo;
        assert_eq!(
            AgentLock::new(&TurnState::Idle, Some(go)),
            AgentLock::MissingKey(go)
        );
        assert_eq!(
            AgentLock::new(&TurnState::Failed, Some(go)),
            AgentLock::MissingKey(go)
        );
        assert_eq!(AgentLock::new(&TurnState::Idle, None), AgentLock::Open);
        assert_eq!(AgentLock::new(&TurnState::Failed, None), AgentLock::Open);
        assert_eq!(
            lock_message(&AgentLock::MissingKey(go)),
            "No OpenCode Go API key yet — add one to use Agent mode."
        );
    }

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
    fn parse_error_marker_is_none_for_valid_sql() {
        assert_eq!(parse_error_marker("SELECT id FROM users"), None);
    }

    #[test]
    fn parse_error_marker_is_some_for_invalid_sql() {
        let marker = parse_error_marker("SELECT FROM").expect("expected a parse error");
        assert!(marker.1.contains("identifier"));
    }

    #[test]
    fn parse_error_marker_is_none_when_it_does_not_even_tokenize() {
        // A lex error is out of scope for this issue — only parser errors
        // get a marker.
        assert_eq!(parse_error_marker("SELECT @foo"), None);
    }
}
