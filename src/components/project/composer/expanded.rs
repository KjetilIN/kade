//! The composer opened up: mode switch, model, then the SQL editor or the
//! agent's text input, with the run (or stop) button in the corner.

use dioxus::prelude::*;

use super::agent_lock::{AgentLock, AgentLockNotice};
use super::keys::{single_line_action, Keystroke};
use super::mode_toggle::ModeToggle;
use super::model_picker::{SlashCommandText, AGENT_INPUT_ID};
use super::sql_editor::SqlEditor;
use super::state::{Composer, InputMode, InputSubmission};
use super::STOP_BUTTON_CLASS;
use crate::agent::commands::parse_slash_command;
use crate::agent::KadeAgentProvider;
use crate::components::{IconArrowUp, IconChevronDown, IconStop};

#[component]
pub fn ExpandedComposer(
    composer: Composer,
    selected_model: String,
    suggestions: Vec<String>,
    editor_style: String,
    tab_spaces: String,
    agent_lock: AgentLock,
    locked: bool,
    working: bool,
    on_submit: Option<EventHandler<InputSubmission>>,
    on_agent_stop: EventHandler<()>,
    on_open_settings: EventHandler<KadeAgentProvider>,
) -> Element {
    let Composer {
        mut text,
        mode,
        mut expanded,
        ..
    } = composer;
    let has_command = parse_slash_command(&text()).is_some();

    rsx! {
        div {
            class: "relative flex flex-col gap-2 rounded-[9px] border border-accent-border bg-bg p-[9px_11px]",
            button {
                r#type: "button",
                aria_label: "Minimize",
                class: "absolute right-2 top-2 flex h-5 w-5 items-center justify-center rounded-[4px] text-fg-faint transition hover:bg-fg/5",
                onclick: move |_| expanded.set(false),
                IconChevronDown { class: "h-4 w-4" }
            }
            div {
                class: "flex items-center gap-2 pr-7",
                ModeToggle { composer, compact: false }
                div { class: "h-3.5 w-px bg-border" }
                button {
                    r#type: "button",
                    class: "flex items-center gap-1.5 font-mono text-[10.5px] text-fg-faint",
                    onclick: move |_| composer.open_model_picker(),
                    span { class: "h-1.5 w-1.5 rounded-full bg-accent" }
                    "{selected_model}"
                }
            }
            if mode() == InputMode::Sql {
                SqlEditor { composer, suggestions, editor_style, tab_spaces, on_submit }
            } else if locked {
                AgentLockNotice { lock: agent_lock, compact: false, on_open_settings }
            } else {
                div {
                    class: "relative font-sans text-sm",
                    if has_command {
                        div {
                            class: "pointer-events-none absolute inset-0 flex items-center overflow-hidden whitespace-pre pr-9",
                            SlashCommandText { text: text() }
                        }
                    }
                    input {
                        id: AGENT_INPUT_ID,
                        r#type: "text",
                        value: text(),
                        placeholder: "Ask a follow-up…",
                        class: if has_command {
                            "w-full bg-transparent pr-9 text-transparent outline-none placeholder:text-fg-faint"
                        } else {
                            "w-full bg-transparent pr-9 text-fg outline-none placeholder:text-fg-faint"
                        },
                        style: "caret-color: var(--color-fg);",
                        oninput: move |event| {
                            let value = event.value();
                            text.set(value.clone());
                            composer.run_slash_command(&value);
                        },
                        onkeydown: move |event| {
                            if let Some(action) = single_line_action(&Keystroke::from_event(&event)) {
                                event.prevent_default();
                                composer.run_shortcut(action, on_submit);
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
    }
}
