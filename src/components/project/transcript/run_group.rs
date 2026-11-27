//! One turn's tool calls, shown as a group above the answer. Once the turn
//! ends it can collapse to an "N steps" line.

use std::collections::HashSet;

use dioxus::prelude::*;

use super::a2ui::AnswerView;
use super::approvals::{NoteApproval, StatementApproval};
use super::tool_row::ToolRow;
use crate::agent::message::ToolCallId;
use crate::agent::tools::tool_types::ToolType;
use crate::agent::transcript::{preview_sql_of, proposed_note, sql_of, ChatItem, Run, ToolStatus};
use crate::components::{IconCheck, IconChevron};
use crate::state::HotkeyBindings;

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

/// How a tool call shows in its run.
#[derive(Debug, PartialEq, Eq)]
enum ToolView {
    /// An `execute_statement` call waiting for approval.
    StatementApproval {
        sql: String,
        /// A read-only query for the rows it would change.
        preview: Option<String>,
    },
    /// A `propose_note` call waiting for approval.
    NoteApproval {
        target: String,
        text: String,
    },
    Row,
}

fn tool_view(name: &str, args: &serde_json::Value, status: &ToolStatus) -> ToolView {
    if *status != ToolStatus::AwaitingApproval {
        return ToolView::Row;
    }
    let statement = (name == ToolType::ExecuteStatement.name())
        .then(|| sql_of(args))
        .flatten()
        .map(|sql| ToolView::StatementApproval {
            sql: sql.to_string(),
            preview: preview_sql_of(args),
        });
    let note = (name == ToolType::ProposeNote.name())
        .then(|| proposed_note(args))
        .flatten()
        .map(|(target, text)| ToolView::NoteApproval { target, text });
    note.or(statement).unwrap_or(ToolView::Row)
}

#[component]
pub fn RunGroup(
    run: Run,
    open: bool,
    collapsible: bool,
    open_runs: Signal<HashSet<String>>,
    hotkeys: HotkeyBindings,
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
                        open_runs
                            .with_mut(|runs| {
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
                    for (index, item) in run.items.into_iter().enumerate() {
                        match item {
                            ChatItem::Tool { call_id, name, args, status } => {
                                match tool_view(&name, &args, &status) {
                                    ToolView::NoteApproval { target, text } => rsx! {
                                        NoteApproval {
                                            key: "{call_id.0}",
                                            call_id,
                                            target,
                                            text,
                                            on_approve,
                                        }
                                    },
                                    ToolView::StatementApproval { sql, preview } => rsx! {
                                        StatementApproval {
                                            key: "{call_id.0}",
                                            call_id,
                                            sql,
                                            preview,
                                            hotkeys: hotkeys.clone(),
                                            on_approve,
                                        }
                                    },
                                    ToolView::Row => rsx! {
                                        ToolRow {
                                            key: "{call_id.0}",
                                            call_id,
                                            name,
                                            args,
                                            status,
                                            on_approve,
                                        }
                                    },
                                }
                            }
                            ChatItem::Assistant(text) => rsx! {
                                div { key: "{index}", class: "text-fg-muted",
                                    // Modules belong in the final answer, but
                                    // one written here still renders as one.
                                    AnswerView { text, interactive: false }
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::agent::tools::output::ToolOutput;

    #[test]
    fn run_summaries_count_steps_and_recoveries() {
        assert_eq!(run_summary(&run(1, 0)), "1 step");
        assert_eq!(run_summary(&run(4, 0)), "4 steps");
        assert_eq!(run_summary(&run(3, 1)), "3 steps · 1 recovered");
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
    fn calls_waiting_for_approval_get_their_own_view() {
        let waiting = ToolStatus::AwaitingApproval;
        assert_eq!(
            tool_view(
                "execute_statement",
                &json!({ "sql": "DELETE FROM a" }),
                &waiting
            ),
            ToolView::StatementApproval {
                sql: "DELETE FROM a".into(),
                preview: None,
            }
        );
        assert_eq!(
            tool_view(
                "propose_note",
                &json!({ "table": "orders", "text": "in cents" }),
                &waiting
            ),
            ToolView::NoteApproval {
                target: "orders".into(),
                text: "in cents".into()
            }
        );
    }

    #[test]
    fn other_calls_show_as_rows() {
        let done = ToolStatus::Done(ToolOutput::ok("x", false));
        assert_eq!(
            tool_view(
                "execute_statement",
                &json!({ "sql": "DELETE FROM a" }),
                &done
            ),
            ToolView::Row
        );
        assert_eq!(
            tool_view(
                "select_query",
                &json!({ "sql": "SELECT 1" }),
                &ToolStatus::AwaitingApproval
            ),
            ToolView::Row
        );
        // An approval request missing its arguments still shows as a row,
        // with Approve / Deny buttons.
        assert_eq!(
            tool_view(
                "execute_statement",
                &json!({}),
                &ToolStatus::AwaitingApproval
            ),
            ToolView::Row
        );
    }
}
