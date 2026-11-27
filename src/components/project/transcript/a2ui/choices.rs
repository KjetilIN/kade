//! Quick replies: picking one sends it as the user's next message. With
//! `multi`, several are picked and sent together; with `allow_other`, the
//! user can type an answer of their own.

use std::collections::BTreeSet;

use dioxus::prelude::*;

use crate::agent::a2ui::Choices;
use crate::components::{Button, ButtonVariant};
use crate::contexts::a2ui::ModuleHost;

const CHIP_CLASS: &str = "a2ui-choice rounded-full border px-2.5 py-1 text-xs transition disabled:cursor-not-allowed disabled:opacity-40";

#[component]
pub fn ChoicesView(choices: Choices, interactive: bool) -> Element {
    let host = use_context::<ModuleHost>();
    let mut picked = use_signal(BTreeSet::<usize>::new);
    let mut other = use_signal(String::new);
    let enabled = interactive && !(host.agent_running)();
    let replies: Vec<String> = choices
        .options
        .iter()
        .map(|option| option.reply().to_string())
        .collect();
    let submit_replies = replies.clone();
    let submit_label = choices
        .submit_label
        .clone()
        .unwrap_or_else(|| "Send".to_string());

    rsx! {
        div { class: "a2ui-choices flex flex-col gap-2",
            if let Some(prompt) = &choices.prompt {
                p { class: "text-xs text-fg-muted", "{prompt}" }
            }
            div { class: "flex flex-wrap gap-1.5",
                for (index, option) in choices.options.iter().enumerate() {
                    {
                        let reply = replies[index].clone();
                        let selected = picked.read().contains(&index);
                        let multi = choices.multi;
                        rsx! {
                            button {
                                key: "{index}",
                                r#type: "button",
                                class: if selected { "{CHIP_CLASS} border-accent bg-accent/15 text-accent" } else { "{CHIP_CLASS} border-accent-border text-fg hover:bg-fg/5" },
                                disabled: !enabled,
                                aria_pressed: if multi { Some(selected.to_string()) } else { None },
                                onclick: move |_| {
                                    if multi {
                                        picked.with_mut(|picked| {
                                            if !picked.remove(&index) {
                                                picked.insert(index);
                                            }
                                        });
                                    } else {
                                        host.reply.call(reply.clone());
                                    }
                                },
                                "{option.label}"
                            }
                        }
                    }
                }
            }
            if choices.allow_other {
                form {
                    class: "flex gap-1.5",
                    onsubmit: move |event| {
                        event.prevent_default();
                        let reply = other_reply(&other.peek());
                        if let Some(text) = reply.filter(|_| enabled) {
                            host.reply.call(text);
                            other.set(String::new());
                        }
                    },
                    input {
                        class: "a2ui-other min-w-0 flex-1 rounded-[6px] border border-border bg-bg px-2.5 py-1 text-xs text-fg placeholder:text-fg-faint focus:border-accent-border focus:outline-none disabled:opacity-40",
                        r#type: "text",
                        placeholder: "Something else…",
                        aria_label: "Another answer",
                        disabled: !enabled,
                        value: "{other}",
                        oninput: move |event| other.set(event.value()),
                    }
                    Button {
                        variant: ButtonVariant::Secondary,
                        button_type: "submit",
                        disabled: !enabled || other_reply(&other.read()).is_none(),
                        small: true,
                        "Send"
                    }
                }
            }
            if choices.multi {
                div {
                    Button {
                        variant: ButtonVariant::Primary,
                        button_type: "button",
                        disabled: !enabled || picked.read().is_empty(),
                        small: true,
                        onclick: move |_| {
                            let text = joined_reply(&submit_replies, &picked.read());
                            host.reply.call(text);
                            picked.write().clear();
                        },
                        "{submit_label}"
                    }
                }
            }
        }
    }
}

/// What the "something else" field sends: its text, unless it's blank.
fn other_reply(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The picked replies, in the order they're listed, as one message.
fn joined_reply(replies: &[String], picked: &BTreeSet<usize>) -> String {
    picked
        .iter()
        .filter_map(|&index| replies.get(index).map(String::as_str))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_answer_is_sent_trimmed_unless_blank() {
        assert_eq!(other_reply("  net revenue \n"), Some("net revenue".into()));
        assert_eq!(other_reply("   "), None);
    }

    #[test]
    fn picked_replies_are_joined_in_list_order() {
        let replies = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        let picked = BTreeSet::from([2, 0]);
        assert_eq!(joined_reply(&replies, &picked), "a, c");
    }
}
