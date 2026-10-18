//! The Agent tab: the conversation, with each turn's tool calls grouped
//! into one run above the answer. A running turn's run is open so its
//! calls can be watched; once the turn ends it collapses to "N steps".

use std::collections::HashSet;

use dioxus::prelude::*;

use crate::agent::message::{NoticeAction, ToolCallId};
use crate::agent::transcript::{blocks, sql_of, Block, ChatItem, Run, ToolStatus};
use crate::components::project::code_block::CodeBlock;
use crate::components::project::markdown::MarkdownText;
use crate::components::project::notice_banner::NoticeBanner;
use crate::components::{Button, ButtonVariant, IconCheck, IconChevron, IconX, Spinner};

/// The one-line heading of a tool call's row.
fn tool_summary(name: &str, status: &ToolStatus) -> String {
    match status {
        ToolStatus::Running => format!("Running {name}…"),
        ToolStatus::AwaitingApproval => format!("{name} needs your approval"),
        ToolStatus::Done(output) if output.is_error => format!("{name} failed"),
        ToolStatus::Done(_) => format!("Ran {name}"),
    }
}

/// The collapsed run's line, e.g. "3 steps · 1 recovered".
fn run_summary(run: &Run) -> String {
    let steps = if run.steps == 1 {
        "1 step".to_string()
    } else {
        format!("{} steps", run.steps)
    };
    if run.recovered == 0 {
        steps
    } else {
        format!("{steps} · {} recovered", run.recovered)
    }
}

/// The element id of a call's row, for scrolling to it.
pub fn tool_row_id(call_id: &ToolCallId) -> String {
    format!("tool-{}", call_id.0)
}

/// The argument as shown: pretty JSON (SQL is shown highlighted instead).
fn json_detail(args: &serde_json::Value) -> String {
    serde_json::to_string_pretty(args).unwrap_or_else(|_| args.to_string())
}

#[component]
pub fn AgentTranscript(
    items: Vec<ChatItem>,
    running: bool,
    /// The keys of runs the user opened after their turn ended.
    open_runs: Signal<HashSet<String>>,
    on_approve: EventHandler<(ToolCallId, bool)>,
    on_notice_action: EventHandler<NoticeAction>,
) -> Element {
    let blocks = blocks(&items);
    rsx! {
        div { id: "agent-transcript", class: "flex min-h-full flex-col gap-4",
            if blocks.is_empty() {
                p { class: "m-auto text-sm text-fg-faint",
                    "Ask a question about your database in Agent mode."
                }
            }
            for (index , block) in blocks.into_iter().enumerate() {
                match block {
                    Block::User(text) => rsx! {
                        div { key: "{index}", class: "flex justify-end",
                            p { class: "max-w-[80%] whitespace-pre-wrap rounded-lg bg-user-bubble px-3 py-2.5 text-[13.5px] text-fg",
                                "{text}"
                            }
                        }
                    },
                    Block::Assistant(text) => rsx! {
                        MarkdownText { key: "{index}", text }
                    },
                    Block::Notice(notice) => rsx! {
                        NoticeBanner { key: "{index}", notice, on_action: on_notice_action }
                    },
                    Block::Run(run) => {
                        let live = run.latest && running;
                        let pending = run.items.iter().any(|item| {
                            matches!(item, ChatItem::Tool { status: ToolStatus::AwaitingApproval, .. })
                        });
                        let open = live || pending || open_runs.read().contains(&run.key);
                        rsx! {
                            RunGroup {
                                key: "{run.key}",
                                run,
                                open,
                                // A live or paused run can't be collapsed.
                                collapsible: !live && !pending,
                                open_runs,
                                on_approve,
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn RunGroup(
    run: Run,
    open: bool,
    collapsible: bool,
    open_runs: Signal<HashSet<String>>,
    on_approve: EventHandler<(ToolCallId, bool)>,
) -> Element {
    let summary = run_summary(&run);
    let key = run.key.clone();
    rsx! {
        div { class: "flex flex-col gap-1",
            if collapsible {
                button {
                    r#type: "button",
                    class: "flex w-fit items-center gap-2 rounded-[6px] px-1 py-0.5 font-mono text-xs text-fg-muted transition hover:text-fg",
                    aria_expanded: "{open}",
                    onclick: move |_| {
                        open_runs.with_mut(|runs| {
                            if !runs.remove(&key) {
                                runs.insert(key.clone());
                            }
                        });
                    },
                    IconChevron { class: "h-3 w-3 transition", open }
                    IconCheck { class: "h-3.5 w-3.5 text-accent" }
                    "{summary}"
                }
            }
            if open {
                div { class: if collapsible { "ml-2 flex flex-col gap-1 border-l border-border pl-3" } else { "flex flex-col gap-1" },
                    for (index , item) in run.items.into_iter().enumerate() {
                        match item {
                            ChatItem::Tool { call_id, name, args, status } => rsx! {
                                ToolRow { key: "{call_id.0}", call_id, name, args, status, on_approve }
                            },
                            ChatItem::Assistant(text) => rsx! {
                                div { key: "{index}", class: "text-fg-muted",
                                    MarkdownText { text }
                                }
                            },
                            _ => rsx! {},
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn ToolRow(
    call_id: ToolCallId,
    name: String,
    args: serde_json::Value,
    status: ToolStatus,
    on_approve: EventHandler<(ToolCallId, bool)>,
) -> Element {
    let mut expanded = use_signal(|| false);
    let failed = matches!(&status, ToolStatus::Done(output) if output.is_error);
    let can_expand = status != ToolStatus::Running;
    let open = expanded() && can_expand;
    let frame = match (open, failed) {
        (false, _) => "border-transparent",
        (true, true) => "border-error-border",
        (true, false) => "border-accent-border",
    };
    let text_class = if failed {
        "text-error-text"
    } else {
        "text-fg-muted"
    };
    let summary = tool_summary(&name, &status);
    let approve_id = call_id.clone();
    let deny_id = call_id.clone();

    rsx! {
        div {
            id: tool_row_id(&call_id),
            class: "rounded-[6px] border {frame} px-2 py-1.5 text-xs",
            div { class: "flex items-center gap-2",
                button {
                    r#type: "button",
                    class: "flex min-w-0 flex-1 items-center gap-2 text-left font-mono {text_class} disabled:cursor-default",
                    disabled: !can_expand,
                    aria_expanded: "{open}",
                    onclick: move |_| expanded.set(!expanded()),
                    {status_icon(&status)}
                    span { class: "truncate", "{summary}" }
                    if can_expand {
                        IconChevron { class: "h-3 w-3 flex-none text-fg-faint transition", open }
                    }
                }
                if status == ToolStatus::AwaitingApproval {
                    Button {
                        variant: ButtonVariant::Primary,
                        button_type: "button",
                        disabled: false,
                        small: true,
                        onclick: move |_| on_approve.call((approve_id.clone(), true)),
                        "Approve"
                    }
                    Button {
                        variant: ButtonVariant::Secondary,
                        button_type: "button",
                        disabled: false,
                        small: true,
                        onclick: move |_| on_approve.call((deny_id.clone(), false)),
                        "Deny"
                    }
                }
            }
            if open {
                div { class: "mt-2 flex flex-col gap-1.5",
                    p { class: "text-[10px] tracking-wide text-fg-faint", "ARGUMENT" }
                    if let Some(sql) = sql_of(&args) {
                        CodeBlock { code: sql.to_string(), sql: true }
                    } else {
                        pre { class: "whitespace-pre-wrap rounded border border-border bg-bg p-2 font-mono text-fg-muted",
                            "{json_detail(&args)}"
                        }
                    }
                    if let ToolStatus::Done(output) = &status {
                        p { class: "mt-1 text-[10px] tracking-wide text-fg-faint", "OUTPUT" }
                        pre {
                            class: if output.is_error { "max-h-64 overflow-auto whitespace-pre-wrap rounded border border-border bg-bg p-2 font-mono text-error-text" } else { "max-h-64 overflow-auto whitespace-pre rounded border border-border bg-bg p-2 font-mono text-fg" },
                            "{output.content}"
                        }
                    }
                }
            }
        }
    }
}

fn status_icon(status: &ToolStatus) -> Element {
    match status {
        ToolStatus::Running => rsx! {
            Spinner { class: "h-3.5 w-3.5" }
        },
        ToolStatus::AwaitingApproval => rsx! {
            span { class: "mx-1 h-2 w-2 flex-none rounded-full bg-accent" }
        },
        ToolStatus::Done(output) if output.is_error => rsx! {
            span { class: "flex h-3.5 w-3.5 flex-none items-center justify-center rounded-full bg-error",
                IconX { class: "h-2 w-2 text-white" }
            }
        },
        ToolStatus::Done(_) => rsx! {
            IconCheck { class: "h-3.5 w-3.5 flex-none text-accent" }
        },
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

    fn run(steps: usize, recovered: usize) -> Run {
        Run {
            key: "a".into(),
            items: Vec::new(),
            steps,
            recovered,
            latest: false,
        }
    }

    #[test]
    fn run_summaries_count_steps_and_recoveries() {
        assert_eq!(run_summary(&run(1, 0)), "1 step");
        assert_eq!(run_summary(&run(4, 0)), "4 steps");
        assert_eq!(run_summary(&run(3, 1)), "3 steps · 1 recovered");
    }

    #[test]
    fn json_arguments_are_pretty_printed() {
        assert_eq!(
            json_detail(&json!({ "table": "users" })),
            "{\n  \"table\": \"users\"\n}"
        );
    }

    #[test]
    fn row_ids_are_derived_from_the_call_id() {
        assert_eq!(tool_row_id(&ToolCallId("toolu_1".into())), "tool-toolu_1");
    }
}
