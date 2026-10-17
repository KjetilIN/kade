//! The Agent tab: the conversation with the agent, one block per
//! `ChatItem`, plus the running indicator and Stop button.

use dioxus::prelude::*;

use crate::agent::message::ToolCallId;
use crate::agent::transcript::{sql_of, ChatItem, ToolStatus};
use crate::components::{Button, ButtonVariant};

/// The one-line heading of a tool call's row.
fn tool_summary(name: &str, status: &ToolStatus) -> String {
    match status {
        ToolStatus::Running => format!("Running {name}…"),
        ToolStatus::AwaitingApproval => format!("{name} needs your approval"),
        ToolStatus::Done(output) if output.is_error => format!("{name} failed"),
        ToolStatus::Done(_) => format!("Ran {name}"),
    }
}

/// The arguments to show for a call: the SQL for a query, else the JSON.
fn tool_detail(args: &serde_json::Value) -> String {
    sql_of(args).map_or_else(|| args.to_string(), str::to_string)
}

#[component]
pub fn AgentTranscript(
    items: Vec<ChatItem>,
    running: bool,
    on_stop: EventHandler<()>,
    on_approve: EventHandler<(ToolCallId, bool)>,
) -> Element {
    rsx! {
        div {
            id: "agent-transcript",
            class: "flex flex-col gap-3",
            if items.is_empty() && !running {
                p { class: "text-sm text-fg-muted",
                    "Ask a question about your database in Agent mode."
                }
            }
            for (index, item) in items.into_iter().enumerate() {
                {render_item(index, item, on_approve)}
            }
            if running {
                div { class: "flex items-center gap-3",
                    span { class: "animate-pulse text-sm text-fg-muted", "Thinking…" }
                    button {
                        r#type: "button",
                        aria_label: "Stop agent",
                        class: "rounded-[6px] border border-border px-2 py-1 text-xs text-fg-muted transition hover:text-fg",
                        onclick: move |_| on_stop.call(()),
                        "Stop"
                    }
                }
            }
        }
    }
}

fn render_item(
    index: usize,
    item: ChatItem,
    on_approve: EventHandler<(ToolCallId, bool)>,
) -> Element {
    match item {
        ChatItem::User(text) => rsx! {
            div { key: "{index}", class: "flex justify-end",
                p { class: "max-w-[80%] whitespace-pre-wrap rounded-[8px] bg-surface px-3 py-2 text-sm text-fg",
                    "{text}"
                }
            }
        },
        ChatItem::Assistant(text) => rsx! {
            p { key: "{index}", class: "whitespace-pre-wrap text-sm text-fg", "{text}" }
        },
        ChatItem::Error(message) => rsx! {
            p { key: "{index}", role: "alert", class: "text-sm text-error", "{message}" }
        },
        ChatItem::Tool {
            call_id,
            name,
            args,
            status,
        } => {
            let summary = tool_summary(&name, &status);
            let detail = tool_detail(&args);
            let failed = matches!(&status, ToolStatus::Done(output) if output.is_error);
            let summary_class = if failed {
                "cursor-pointer text-error"
            } else {
                "cursor-pointer text-fg-muted"
            };
            let deny_id = call_id.clone();
            rsx! {
                details { key: "{index}", class: "rounded-[6px] border border-border px-3 py-2 text-xs",
                    summary { class: summary_class, "{summary}" }
                    pre { class: "mt-2 whitespace-pre-wrap font-mono text-fg-muted", "{detail}" }
                    if let ToolStatus::Done(output) = &status {
                        pre { class: "mt-2 max-h-64 overflow-auto whitespace-pre-wrap font-mono text-fg",
                            "{output.content}"
                        }
                    }
                    if status == ToolStatus::AwaitingApproval {
                        div { class: "mt-2 flex gap-2",
                            Button {
                                variant: ButtonVariant::Primary,
                                button_type: "button",
                                disabled: false,
                                onclick: move |_| on_approve.call((call_id.clone(), true)),
                                "Approve"
                            }
                            Button {
                                variant: ButtonVariant::Secondary,
                                button_type: "button",
                                disabled: false,
                                onclick: move |_| on_approve.call((deny_id.clone(), false)),
                                "Deny"
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::agent::tools::output::ToolOutput;

    #[test]
    fn summaries_describe_each_status() {
        assert_eq!(
            tool_summary("read_schema", &ToolStatus::Running),
            "Running read_schema…"
        );
        assert_eq!(
            tool_summary("select_query", &ToolStatus::AwaitingApproval),
            "select_query needs your approval"
        );
        assert_eq!(
            tool_summary(
                "select_query",
                &ToolStatus::Done(ToolOutput::ok("x", false))
            ),
            "Ran select_query"
        );
        assert_eq!(
            tool_summary("select_query", &ToolStatus::Done(ToolOutput::error("bad"))),
            "select_query failed"
        );
    }

    #[test]
    fn detail_shows_sql_when_there_is_some() {
        assert_eq!(tool_detail(&json!({ "sql": "SELECT 1" })), "SELECT 1");
        assert_eq!(
            tool_detail(&json!({ "table": "users" })),
            r#"{"table":"users"}"#
        );
        assert_eq!(tool_detail(&json!({})), "{}");
    }
}
