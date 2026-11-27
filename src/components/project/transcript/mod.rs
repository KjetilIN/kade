//! The Agent tab: the conversation, with each turn's tool calls grouped
//! into one run above the answer. A running turn's run is open so its
//! calls can be watched; once the turn ends it stays listed, or collapses
//! to "N steps" when the `collapse_tool_calls` setting is on.

mod a2ui;
mod approvals;
mod code_block;
mod markdown_view;
mod notice_banner;
mod run_group;
mod tool_row;

use std::collections::HashSet;

use dioxus::prelude::*;

use a2ui::AnswerView;
pub use notice_banner::notice_icon;
use notice_banner::NoticeBanner;
use run_group::RunGroup;
pub use tool_row::tool_row_id;

use crate::agent::message::{NoticeAction, SelectionContext, ToolCallId};
use crate::agent::transcript::{
    blocks, diagrams_in, latest_answer, pending_step, Block, ChatItem, ToolStatus,
};
use crate::components::js;
use crate::components::project::MiniDiagram;
use crate::components::Spinner;
use crate::db::schema::display_table_name;
use crate::state::HotkeyBindings;

#[component]
pub fn AgentTranscript(
    items: Vec<ChatItem>,
    running: bool,
    /// The keys of runs the user opened after their turn ended.
    open_runs: Signal<HashSet<String>>,
    /// Fold a finished turn's tool calls into one "N steps" line.
    collapse_tool_calls: bool,
    /// For the approve/reject shortcut labels.
    hotkeys: HotkeyBindings,
    on_approve: EventHandler<(ToolCallId, bool)>,
    on_notice_action: EventHandler<NoticeAction>,
    /// "Open in diagram" on a diagram drawn in the chat: its tables and
    /// caption.
    on_open_tables: EventHandler<(Vec<String>, String)>,
) -> Element {
    let blocks = blocks(&items);
    // Only the latest answer's quick replies can still be picked.
    let answerable = latest_answer(&blocks);
    let thinking = pending_step(&items, running);
    rsx! {
        div {
            id: "agent-transcript",
            // `flex-none`: as a shrinkable flex item it would stay the
            // container's height and overflow it, and the ResizeObserver
            // that follows the bottom would never see it grow.
            class: "flex min-h-full flex-none flex-col gap-4",
            onmounted: move |_| {
                js::follow_transcript_bottom();
            },
            if blocks.is_empty() {
                p { class: "m-auto text-sm text-fg-faint",
                    "Ask a question about your database in Agent mode."
                }
            }
            for (index, block) in blocks.into_iter().enumerate() {
                match block {
                    Block::User(text) => rsx! {
                        div { key: "{index}", class: "flex justify-end",
                            p { class: "max-w-[80%] whitespace-pre-wrap rounded-lg bg-user-bubble px-3 py-2.5 text-[13.5px] text-fg",
                                "{text}"
                            }
                        }
                    },
                    Block::Context(context) => rsx! {
                        SelectionContextChip { key: "{index}", context }
                    },
                    Block::Assistant(text) => rsx! {
                        AnswerView { key: "{index}", text, interactive: answerable == Some(index) }
                    },
                    Block::Notice(notice) => rsx! {
                        NoticeBanner { key: "{index}", notice, on_action: on_notice_action }
                    },
                    Block::Run(run) => {
                        let live = run.latest && running;
                        let pending = run
                            .items
                            .iter()
                            .any(|item| {
                                matches!(
                                    item,
                                    ChatItem::Tool { status: ToolStatus::AwaitingApproval, .. }
                                )
                            });
                        // A live or paused run can't be collapsed.
                        let collapsible = collapse_tool_calls && !live && !pending;
                        let open = !collapsible || open_runs.read().contains(&run.key);
                        let diagrams = diagrams_in(&run.items);
                        rsx! {
                            RunGroup {
                                key: "{run.key}",
                                run,
                                open,
                                collapsible,
                                open_runs,
                                hotkeys: hotkeys.clone(),
                                on_approve,
                            }
                            // Shown under the run even when it's collapsed:
                            // the diagram is part of the answer.
                            for (call_id, tables, caption) in diagrams {
                                {
                                    let keys: Vec<String> = tables.keyed_tables()
                                        .map(|(key, _, _)| key)
                                        .collect();
                                    let open_caption = caption.clone();
                                    rsx! {
                                        MiniDiagram {
                                            key: "diagram-{call_id.0}",
                                            tables,
                                            caption,
                                            on_open: move |()| on_open_tables.call((keys.clone(), open_caption.clone())),
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if let Some(label) = thinking {
                div {
                    id: "agent-thinking",
                    role: "status",
                    class: "flex items-center gap-2 px-2 py-1.5 font-mono text-xs text-fg-muted",
                    Spinner { class: "h-3.5 w-3.5" }
                    "{label}"
                }
            }
        }
    }
}

/// The diagram tables sent along with the user's message above it.
#[component]
fn SelectionContextChip(context: SelectionContext) -> Element {
    let count = context.tables.len();
    let names = context
        .tables
        .iter()
        .map(|table| display_table_name(table))
        .collect::<Vec<_>>()
        .join(", ");
    rsx! {
        details { class: "agent-context -mt-2 self-end text-right text-[11px] text-fg-muted",
            summary { class: "cursor-pointer list-none",
                span { class: "rounded-full border border-accent-border px-2 py-0.5 text-accent",
                    if count == 1 {
                        "1 table from the diagram"
                    } else {
                        "{count} tables from the diagram"
                    }
                }
                span { class: "ml-2 text-fg-faint", "{names}" }
            }
            pre { class: "mt-2 max-w-[80%] whitespace-pre-wrap rounded border border-border bg-bg p-2 text-left font-mono text-fg-muted",
                "{context.text}"
            }
        }
    }
}
