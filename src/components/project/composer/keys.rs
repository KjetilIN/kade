//! What a key press in the composer does, decided apart from the event so
//! the rules can be tested.

use dioxus::prelude::*;

/// A key press with the modifiers the composer cares about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keystroke {
    pub key: Key,
    /// Cmd on macOS, Ctrl elsewhere (either counts).
    pub command: bool,
    pub shift: bool,
}

impl Keystroke {
    pub fn from_event(event: &KeyboardEvent) -> Self {
        let modifiers = event.modifiers();
        Self {
            key: event.key(),
            command: modifiers.meta() || modifiers.ctrl(),
            shift: modifiers.shift(),
        }
    }

    fn is_letter(&self, letter: &str) -> bool {
        matches!(&self.key, Key::Character(c) if c.eq_ignore_ascii_case(letter))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    NextSuggestion,
    PreviousSuggestion,
    DismissSuggestions,
    AcceptSuggestion,
    Submit,
    /// Cmd/Ctrl+E: expand or minimize the composer.
    ToggleExpanded,
    /// Tab without suggestions: indent.
    InsertTab,
}

/// The SQL editor: arrows, Escape, Enter and Tab work the suggestion list
/// while it's open. Plain Enter (or Cmd/Ctrl+Enter) submits; Shift+Enter is
/// left alone so the textarea inserts a newline.
pub fn sql_editor_action(keystroke: &Keystroke, has_suggestions: bool) -> Option<KeyAction> {
    let key = &keystroke.key;
    if has_suggestions {
        match key {
            Key::ArrowDown => return Some(KeyAction::NextSuggestion),
            Key::ArrowUp => return Some(KeyAction::PreviousSuggestion),
            Key::Escape => return Some(KeyAction::DismissSuggestions),
            Key::Enter | Key::Tab if !keystroke.command && !keystroke.shift => {
                return Some(KeyAction::AcceptSuggestion);
            }
            _ => {}
        }
    }
    if *key == Key::Enter && !keystroke.shift {
        Some(KeyAction::Submit)
    } else if keystroke.command && keystroke.is_letter("e") {
        Some(KeyAction::ToggleExpanded)
    } else if *key == Key::Tab {
        Some(KeyAction::InsertTab)
    } else {
        None
    }
}

/// The one-line inputs (agent text, the minimized pill): Cmd/Ctrl+Enter
/// submits, Cmd/Ctrl+E expands or minimizes.
pub fn single_line_action(keystroke: &Keystroke) -> Option<KeyAction> {
    if !keystroke.command {
        None
    } else if keystroke.key == Key::Enter {
        Some(KeyAction::Submit)
    } else if keystroke.is_letter("e") {
        Some(KeyAction::ToggleExpanded)
    } else {
        None
    }
}

/// The next row of a list of `len`, wrapping to the top.
pub const fn next_index(current: usize, len: usize) -> usize {
    if len == 0 {
        0
    } else {
        (current + 1) % len
    }
}

/// The previous row of a list of `len`, wrapping to the bottom.
pub const fn previous_index(current: usize, len: usize) -> usize {
    if len == 0 {
        0
    } else {
        (current + len - 1) % len
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: Key) -> Keystroke {
        Keystroke {
            key,
            command: false,
            shift: false,
        }
    }

    fn command(key: Key) -> Keystroke {
        Keystroke {
            command: true,
            ..self::key(key)
        }
    }

    fn shift(key: Key) -> Keystroke {
        Keystroke {
            shift: true,
            ..self::key(key)
        }
    }

    #[test]
    fn suggestions_take_the_arrows_escape_enter_and_tab() {
        assert_eq!(
            sql_editor_action(&key(Key::ArrowDown), true),
            Some(KeyAction::NextSuggestion)
        );
        assert_eq!(
            sql_editor_action(&key(Key::ArrowUp), true),
            Some(KeyAction::PreviousSuggestion)
        );
        assert_eq!(
            sql_editor_action(&key(Key::Escape), true),
            Some(KeyAction::DismissSuggestions)
        );
        assert_eq!(
            sql_editor_action(&key(Key::Enter), true),
            Some(KeyAction::AcceptSuggestion)
        );
        assert_eq!(
            sql_editor_action(&key(Key::Tab), true),
            Some(KeyAction::AcceptSuggestion)
        );
    }

    #[test]
    fn without_suggestions_enter_submits_and_tab_indents() {
        assert_eq!(
            sql_editor_action(&key(Key::Enter), false),
            Some(KeyAction::Submit)
        );
        assert_eq!(
            sql_editor_action(&key(Key::Tab), false),
            Some(KeyAction::InsertTab)
        );
        assert_eq!(sql_editor_action(&key(Key::ArrowDown), false), None);
        assert_eq!(sql_editor_action(&key(Key::Escape), false), None);
    }

    #[test]
    fn shift_enter_is_a_newline_and_command_enter_submits_even_with_suggestions() {
        assert_eq!(sql_editor_action(&shift(Key::Enter), false), None);
        assert_eq!(sql_editor_action(&shift(Key::Enter), true), None);
        assert_eq!(
            sql_editor_action(&command(Key::Enter), true),
            Some(KeyAction::Submit)
        );
        assert_eq!(
            sql_editor_action(&shift(Key::Tab), true),
            Some(KeyAction::InsertTab)
        );
    }

    #[test]
    fn command_e_toggles_in_either_case() {
        let lower = command(Key::Character("e".into()));
        let upper = command(Key::Character("E".into()));
        assert_eq!(
            sql_editor_action(&lower, false),
            Some(KeyAction::ToggleExpanded)
        );
        assert_eq!(single_line_action(&upper), Some(KeyAction::ToggleExpanded));
        assert_eq!(
            sql_editor_action(&key(Key::Character("e".into())), false),
            None
        );
    }

    #[test]
    fn one_line_inputs_only_react_to_command_shortcuts() {
        assert_eq!(
            single_line_action(&command(Key::Enter)),
            Some(KeyAction::Submit)
        );
        assert_eq!(single_line_action(&key(Key::Enter)), None);
        assert_eq!(single_line_action(&command(Key::Tab)), None);
    }

    #[test]
    fn list_indexes_wrap_around() {
        assert_eq!(next_index(2, 3), 0);
        assert_eq!(next_index(0, 3), 1);
        assert_eq!(previous_index(0, 3), 2);
        assert_eq!(next_index(5, 0), 0);
        assert_eq!(previous_index(5, 0), 0);
    }
}
