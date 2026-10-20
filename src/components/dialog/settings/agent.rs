use dioxus::prelude::*;

use crate::components::Toggle;
use crate::state::SettingsState;

#[component]
pub(super) fn AgentPage(mut draft: Signal<SettingsState>) -> Element {
    // Turning destructive queries on goes through an explicit confirmation
    // step; turning them off doesn't (#127).
    let mut confirming = use_signal(|| false);

    rsx! {
        div { class: "flex max-w-[600px] flex-col gap-[18px]",
            Toggle {
                id: "settings-collapse-tool-calls".to_string(),
                label: "Collapse tool calls when a turn finishes".to_string(),
                description: "When on, a finished answer's tool calls fold into a single \"N steps\" line you can click to expand. When off, they stay listed one by one."
                    .to_string(),
                checked: draft.read().collapse_tool_calls,
                onchange: move |value| draft.with_mut(|d| d.collapse_tool_calls = value),
            }
            Toggle {
                id: "settings-allow-destructive-queries".to_string(),
                label: "Allow the agent to run destructive queries".to_string(),
                description: "When on, the agent can run INSERT, UPDATE, DELETE and schema changes after you approve each one. When off, it can only suggest them for you to run yourself."
                    .to_string(),
                checked: draft.read().allow_agent_destructive_queries,
                onchange: move |value: bool| {
                    if value {
                        confirming.set(true);
                    } else {
                        confirming.set(false);
                        draft.with_mut(|d| d.allow_agent_destructive_queries = false);
                    }
                },
            }
            if confirming() {
                div {
                    id: "confirm-allow-destructive",
                    role: "alertdialog",
                    aria_label: "Allow destructive queries?",
                    class: "flex flex-col gap-3 rounded-[6px] border border-error-border bg-error/10 p-4",
                    p { class: "text-[13px] font-medium text-error", "Allow destructive queries?" }
                    p { class: "text-[12px] text-fg-muted",
                        "The agent will be able to change or delete data and alter the schema of the connected database. You'll be asked to approve every statement before it runs, but an approved change can't be undone."
                    }
                    div { class: "flex justify-end gap-2",
                        button {
                            id: "cancel-allow-destructive",
                            r#type: "button",
                            class: "rounded-[6px] border border-border px-3 py-1.5 text-sm text-fg transition hover:bg-bg",
                            onclick: move |_| confirming.set(false),
                            "Cancel"
                        }
                        button {
                            id: "confirm-allow-destructive-button",
                            r#type: "button",
                            class: "rounded-[6px] border border-error-border bg-error/10 px-3 py-1.5 text-sm text-error transition hover:bg-error/20",
                            onclick: move |_| {
                                confirming.set(false);
                                draft.with_mut(|d| d.allow_agent_destructive_queries = true);
                            },
                            "Allow destructive queries"
                        }
                    }
                }
            }
        }
    }
}
