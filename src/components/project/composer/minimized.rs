//! The composer collapsed to a one-line pill under the output.

use dioxus::prelude::*;

use super::agent_lock::{AgentLock, AgentLockNotice};
use super::keys::{single_line_action, Keystroke};
use super::mode_toggle::ModeToggle;
use super::model_picker::SlashCommandText;
use super::state::{Composer, InputMode, InputSubmission};
use super::STOP_BUTTON_CLASS;
use crate::agent::commands::parse_slash_command;
use crate::agent::KadeAgentProvider;
use crate::components::syntax::syntax_class;
use crate::components::{modifier_label, IconArrowUp, IconChevronUp, IconStop};
use crate::sql::highlight::highlighted_spans;

#[component]
pub fn MinimizedComposer(
    composer: Composer,
    selected_model: String,
    agent_lock: AgentLock,
    locked: bool,
    working: bool,
    on_submit: Option<EventHandler<InputSubmission>>,
    on_agent_stop: EventHandler<()>,
    on_open_settings: EventHandler<KadeAgentProvider>,
) -> Element {
    let Composer {
        text,
        mode,
        mut expanded,
        ..
    } = composer;
    let modifier = modifier_label(cfg!(target_os = "macos"));
    let has_text = !text().trim().is_empty();
    let has_command = parse_slash_command(&text()).is_some();
    let segments = highlighted_spans(&text())
        .into_iter()
        .map(|(text, syntax)| (text, syntax_class(syntax)));
    let on_shortcut = move |event: KeyboardEvent| {
        if let Some(action) = single_line_action(&Keystroke::from_event(&event)) {
            event.prevent_default();
            composer.run_shortcut(action, on_submit);
        }
    };

    rsx! {
        div {
            class: "flex h-9 items-center gap-2 rounded-full border border-border bg-bg px-[7px] py-[6px]",
            ModeToggle { composer, compact: true }
            button {
                r#type: "button",
                title: "{selected_model}",
                aria_label: "Model: {selected_model}",
                class: "flex h-[22px] w-[22px] flex-shrink-0 items-center justify-center",
                onclick: move |_| composer.open_model_picker(),
                span { class: "h-1.5 w-1.5 rounded-full bg-accent" }
            }
            if mode() == InputMode::Sql {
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
                        value: text(),
                        placeholder: "Ask kade or write SQL…",
                        class: "w-full cursor-text overflow-hidden text-ellipsis whitespace-nowrap bg-transparent font-mono text-xs text-transparent outline-none placeholder:text-fg-faint",
                        style: "caret-color: var(--color-fg);",
                        onclick: move |_| expanded.set(true),
                        oninput: move |event| composer.set_pill_text(event.value()),
                        onkeydown: on_shortcut,
                    }
                }
            } else if locked {
                AgentLockNotice { lock: agent_lock, compact: true, on_open_settings }
            } else {
                div {
                    class: "relative min-w-0 flex-1 font-mono text-xs",
                    if has_command {
                        div {
                            class: "pointer-events-none absolute inset-0 flex items-center overflow-hidden whitespace-pre",
                            SlashCommandText { text: text() }
                        }
                    }
                    input {
                        r#type: "text",
                        value: text(),
                        placeholder: "Ask kade or write SQL…",
                        class: if has_command {
                            "w-full cursor-text overflow-hidden text-ellipsis whitespace-nowrap bg-transparent text-transparent outline-none placeholder:text-fg-faint"
                        } else {
                            "w-full cursor-text overflow-hidden text-ellipsis whitespace-nowrap bg-transparent text-fg outline-none placeholder:text-fg-faint"
                        },
                        style: "caret-color: var(--color-fg);",
                        onclick: move |_| expanded.set(true),
                        oninput: move |event| {
                            let value = event.value();
                            composer.set_pill_text(value.clone());
                            composer.run_slash_command(&value);
                        },
                        onkeydown: on_shortcut,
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
                onclick: move |_| expanded.set(true),
                IconChevronUp { class: "h-3.5 w-3.5" }
            }
        }
    }
}
