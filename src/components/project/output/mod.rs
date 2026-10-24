//! The project page's output area: the tab switcher, then the query
//! results, the agent transcript or the schema diagram.

mod results_table;
mod tabs;

use std::collections::HashSet;

use dioxus::prelude::*;

use crate::agent::message::{NoticeAction, ToolCallId};
use crate::agent::transcript::{ChatItem, TurnState};
use crate::components::project::{AgentTranscript, SchemaDiagram};
use crate::components::use_toast;
use crate::db::result::{QueryOutput, QueryStats};
use crate::db::schema::SchemaSnapshot;
use crate::state::HotkeyBindings;
use crate::views::diagram_session::use_diagram;
use results_table::{render_query_output, render_table_overlays, use_table_controls};
use tabs::OutputTabs;

/// Which tab of the output canvas is showing. Owned by the project page, so
/// sending an agent message can switch to the Agent tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputView {
    Query,
    Agent,
    Diagram,
}

#[component]
pub fn OutputCanvas(
    query: String,
    output: QueryOutput,
    stats: Option<QueryStats>,
    on_rerun: EventHandler<String>,
    mut active_view: Signal<OutputView>,
    agent_items: Vec<ChatItem>,
    agent_running: bool,
    agent_state: TurnState,
    /// A turn ended while another tab was showing.
    agent_unseen: bool,
    agent_open_runs: Signal<HashSet<String>>,
    /// Fold a finished turn's tool calls into one "N steps" line.
    agent_collapse_tool_calls: bool,
    agent_hotkeys: HotkeyBindings,
    on_agent_approve: EventHandler<(ToolCallId, bool)>,
    on_agent_notice_action: EventHandler<NoticeAction>,
    /// Shows the Agent tab and scrolls to the call waiting for approval.
    on_show_approval: EventHandler<()>,
    project_id: String,
    connected: bool,
    schema_loading: bool,
    schema: Option<SchemaSnapshot>,
) -> Element {
    let awaiting_approval = agent_state == TurnState::AwaitingApproval;
    let diagram = use_diagram();
    let open_schema = schema.clone();
    let table_controls = use_table_controls(&query, &output);
    let toast = use_toast();

    rsx! {
        main { class: "output-canvas flex min-h-0 w-full flex-1 flex-col overflow-hidden",
            OutputTabs { active_view, agent_state, agent_unseen }
            if awaiting_approval {
                div {
                    id: "agent-approval-bar",
                    role: "status",
                    class: "flex flex-shrink-0 items-center gap-2 border-b border-accent-border bg-surface px-4 py-1.5 text-xs text-fg",
                    span { class: "h-1.5 w-1.5 rounded-full bg-accent" }
                    span { class: "flex-1", "Agent is waiting for your approval" }
                    button {
                        r#type: "button",
                        class: "text-accent transition hover:underline",
                        onclick: move |_| on_show_approval.call(()),
                        "Show"
                    }
                }
            }
            if active_view() == OutputView::Diagram {
                SchemaDiagram {
                    project_id,
                    connected,
                    schema_loading,
                    schema,
                }
            } else {
                div {
                    class: "output-scroll flex min-h-0 flex-1 flex-col gap-2 overflow-auto p-4",
                    onclick: move |_| table_controls.close_menus(),
                    match active_view() {
                        OutputView::Query => rsx! {
                            {render_query_output(&query, output, &table_controls, toast, on_rerun)}
                            if let Some(stats) = stats {
                                p { class: "text-xs text-fg-faint",
                                    if stats.statement_count > 1 {
                                        "{stats.statement_count} statements executed in {stats.elapsed_ms}ms"
                                    } else {
                                        "{stats.row_count} rows · {stats.elapsed_ms}ms"
                                    }
                                }
                            }
                        },
                        OutputView::Agent => rsx! {
                            AgentTranscript {
                                items: agent_items,
                                running: agent_running,
                                open_runs: agent_open_runs,
                                collapse_tool_calls: agent_collapse_tool_calls,
                                hotkeys: agent_hotkeys,
                                on_approve: on_agent_approve,
                                on_notice_action: on_agent_notice_action,
                                on_open_tables: move |(tables, caption): (Vec<String>, String)| {
                                    diagram.open_view(tables, caption, None, open_schema.as_ref());
                                    active_view.set(OutputView::Diagram);
                                },
                            }
                        },
                        OutputView::Diagram => rsx! {},
                    }
                }
            }
        }
        {render_table_overlays(&table_controls, toast)}
    }
}
