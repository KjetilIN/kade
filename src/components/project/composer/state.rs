//! The composer's state, shared by its expanded and minimized forms, and
//! what the user can do with it.

use std::time::Duration;

use dioxus::prelude::*;

use super::keys::KeyAction;
use super::model_picker::{focus_input_at_end, AGENT_INPUT_ID};
use crate::agent::commands::{self, is_command, parse_slash_command, CommandOutcome, SlashCommand};
use crate::sql::autocomplete;
use crate::sql::lexer::{self, Span};
use crate::sql::parser;

/// How long to wait after the last keystroke before re-parsing (#79) — the
/// parser runs on a debounce, not on every keystroke, to avoid redoing it
/// dozens of times while the user is still typing.
const PARSE_DEBOUNCE: Duration = Duration::from_millis(400);

/// The minimized pill has no live text measurement, so "would this wrap
/// past one line" is approximated with a character count.
const MINIMIZED_WRAP_THRESHOLD: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Sql,
    Agent,
}

/// What the composer hands the project page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputSubmission {
    pub value: String,
    pub mode: InputMode,
}

/// The composer's signals.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Composer {
    pub text: Signal<String>,
    pub mode: Signal<InputMode>,
    pub expanded: Signal<bool>,
    /// The SQL editor's scroll position, which the gutter and the
    /// highlighting overlay follow.
    pub scroll_top: Signal<f64>,
    pub selected_suggestion: Signal<usize>,
    pub suggestions_dismissed: Signal<bool>,
    /// The SQL's parse error, once the debounced check has run (#79).
    pub error_marker: Signal<Option<(Span, String)>>,
    parse_generation: Signal<u64>,
    pub picker_open: Signal<bool>,
}

pub fn use_composer() -> Composer {
    Composer {
        text: use_signal(String::new),
        mode: use_signal(|| InputMode::Sql),
        expanded: use_signal(|| true),
        scroll_top: use_signal(|| 0.0),
        selected_suggestion: use_signal(|| 0),
        suggestions_dismissed: use_signal(|| false),
        error_marker: use_signal(|| None),
        parse_generation: use_signal(|| 0),
        picker_open: use_signal(|| false),
    }
}

impl Composer {
    /// Sends the text, unless it's blank. Agent mode clears so a follow-up
    /// starts fresh; SQL mode keeps the query visible so re-expanding shows
    /// it ready to tweak and re-run.
    pub fn submit(mut self, on_submit: Option<EventHandler<InputSubmission>>) {
        let value = self.text.peek().trim().to_string();
        if value.is_empty() {
            return;
        }
        let mode = *self.mode.peek();
        if let Some(handler) = on_submit {
            handler.call(InputSubmission { value, mode });
        }
        if mode == InputMode::Agent {
            self.text.set(String::new());
        }
        self.expanded.set(false);
    }

    pub fn toggle_expanded(mut self) {
        let expanded = *self.expanded.peek();
        self.expanded.set(!expanded);
    }

    /// Runs a one-line input's shortcut: submit or expand/minimize.
    pub fn run_shortcut(self, action: KeyAction, on_submit: Option<EventHandler<InputSubmission>>) {
        match action {
            KeyAction::Submit => self.submit(on_submit),
            KeyAction::ToggleExpanded => self.toggle_expanded(),
            _ => {}
        }
    }

    /// Typing in the minimized pill: expands once the text no longer fits.
    pub fn set_pill_text(mut self, value: String) {
        let overflow = value.chars().count() > MINIMIZED_WRAP_THRESHOLD;
        self.text.set(value);
        if overflow {
            self.expanded.set(true);
        }
    }

    /// Opens the `/model` picker, starting the command if it isn't typed
    /// yet. Agent mode only: SQL text never starts a slash command.
    pub fn open_model_picker(mut self) {
        if *self.mode.peek() != InputMode::Agent {
            return;
        }
        if !is_command(&self.text.peek(), SlashCommand::Model) {
            self.text.set(format!("/{} ", SlashCommand::Model.name()));
        }
        self.expanded.set(true);
        self.picker_open.set(true);
    }

    pub fn close_model_picker(mut self) {
        self.picker_open.set(false);
        focus_input_at_end(AGENT_INPUT_ID);
    }

    /// Runs kade's slash-command handling for agent text as it's typed.
    pub fn run_slash_command(self, text: &str) {
        if let Some(parsed) = parse_slash_command(text) {
            match commands::handle(parsed.command) {
                CommandOutcome::OpenModelPicker => self.open_model_picker(),
                // Runs on submit instead (see the project page), not while typing.
                CommandOutcome::ClearConversation => {}
            }
        }
    }

    /// Typing in the SQL editor: new text, suggestions back, and a fresh
    /// parse check.
    pub fn set_sql_text(mut self, value: String) {
        self.text.set(value);
        self.selected_suggestion.set(0);
        self.suggestions_dismissed.set(false);
        self.schedule_parse_check();
    }

    /// Appends `text` (a schema browser click, #85) to the SQL, separated
    /// by a space. Appended at the end rather than at the caret: Dioxus
    /// desktop has no Rust-side access to the textarea's caret position.
    pub fn insert(mut self, text: &str) {
        self.text.with_mut(|value| append_word(value, text));
        self.mode.set(InputMode::Sql);
        self.expanded.set(true);
        self.schedule_parse_check();
    }

    /// Replaces the SQL with `text` (an agent module's "Open in editor"),
    /// in SQL mode, ready to edit and run.
    pub fn open(mut self, text: &str) {
        self.mode.set(InputMode::Sql);
        self.expanded.set(true);
        self.set_sql_text(text.to_string());
    }

    /// Replaces the word currently being completed with `suggestion`.
    pub fn accept_suggestion(mut self, suggestion: &str) {
        self.text
            .with_mut(|value| *value = complete_word(value, suggestion));
    }

    /// Clears any existing marker immediately (so a stale one never lingers
    /// past an edit that already changed the text) and schedules a
    /// debounced re-parse; a newer call's generation makes an in-flight
    /// older one a no-op when it eventually wakes up.
    fn schedule_parse_check(mut self) {
        let text = self.text.peek().clone();
        let generation = *self.parse_generation.peek() + 1;
        self.parse_generation.set(generation);
        self.error_marker.set(None);
        spawn(async move {
            tokio::time::sleep(PARSE_DEBOUNCE).await;
            if *self.parse_generation.peek() != generation {
                return;
            }
            self.error_marker.set(parse_error_marker(&text));
        });
    }
}

/// `value` with `word` appended, after a space unless it's empty or already
/// ends in whitespace.
fn append_word(value: &mut String, word: &str) {
    if !value.is_empty() && !value.ends_with(char::is_whitespace) {
        value.push(' ');
    }
    value.push_str(word);
}

/// `value` with the word being completed (see `autocomplete::current_word`)
/// replaced by `suggestion`, plus a trailing space so the completed word no
/// longer re-matches itself as a fresh partial word.
fn complete_word(value: &str, suggestion: &str) -> String {
    let word_len = autocomplete::current_word(value).len();
    format!("{}{suggestion} ", &value[..value.len() - word_len])
}

/// Parses `text` and, if it doesn't parse cleanly, returns the error's span
/// and message for the inline marker (#79). `None` both when it parses and
/// when it doesn't even tokenize (a lex error isn't a parse error).
fn parse_error_marker(text: &str) -> Option<(Span, String)> {
    let tokens = lexer::tokenize(text).ok()?;
    let error = parser::parse(&tokens).err()?;
    Some((error.span, error.message))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(parse_error_marker("SELECT @foo"), None);
    }

    #[test]
    fn inserted_words_are_separated_by_one_space() {
        let mut value = String::new();
        append_word(&mut value, "orders");
        assert_eq!(value, "orders");
        append_word(&mut value, "id");
        assert_eq!(value, "orders id");
        let mut spaced = "SELECT ".to_string();
        append_word(&mut spaced, "id");
        assert_eq!(spaced, "SELECT id");
    }

    #[test]
    fn completing_replaces_the_partial_word() {
        assert_eq!(
            complete_word("SELECT * FROM cu", "customers"),
            "SELECT * FROM customers "
        );
        assert_eq!(complete_word("SELECT ", "id"), "SELECT id ");
        assert_eq!(complete_word("", "SELECT"), "SELECT ");
    }
}
