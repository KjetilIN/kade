//! The project page's effects: connecting, applying what finished tool
//! calls ask for, and keeping the Agent tab in step with the conversation.

use std::time::Duration;

use dioxus::prelude::*;

use super::turn_settings;
use crate::agent::message::ToolCallId;
use crate::agent::selection_context::selection_context;
use crate::agent::transcript::{self, ChatItem, ToolStatus};
use crate::components::{js, tool_row_id, OutputView};
use crate::contexts::toast::ToastState;
use crate::session::a2ui::ModuleSession;
use crate::session::agent::AgentSession;
use crate::session::diagram::DiagramSession;
use crate::session::query::ExecutionSettings;
use crate::session::ModelLists;
use crate::state::{ProjectStateManager, SettingsState};

/// Runs the queries behind the chat's `a2ui` modules (each module's
/// queries once it appears, and again whenever a control changes them) and
/// the previews of statements waiting for approval.
pub fn use_run_module_queries(
    project_id: String,
    projects: Signal<ProjectStateManager>,
    settings: Signal<SettingsState>,
    agent: AgentSession,
    modules: ModuleSession,
) {
    use_effect(move || {
        // Rows the agent already read checking its answer: shown as they
        // are, not run again. They arrive before the answer itself, so
        // they're here by the time its modules are.
        let mut module_rows = agent.module_rows;
        let prefetched = std::mem::take(&mut *module_rows.write());
        if !prefetched.is_empty() {
            modules.seed(prefetched);
        }
        let items = agent.items.read();
        let schema = projects
            .peek()
            .get_project(&project_id)
            .and_then(|project| project.schema().cloned());
        let missing = modules.missing(&transcript::modules_in(&items), schema.as_ref());
        let previews = modules.missing_previews(transcript::previews_in(&items));
        drop(items);
        if missing.is_empty() && previews.is_empty() {
            return;
        }
        let run = ExecutionSettings::from_settings(&settings.peek());
        for sql in missing {
            modules.run(projects, &project_id, sql, run);
        }
        for (call_id, sql) in previews {
            modules.run_preview(projects, &project_id, call_id, &sql, run);
        }
    });
}

/// How long the Agent tab gets to render a row before it's scrolled to.
const ROW_RENDER_DELAY: Duration = Duration::from_millis(50);

/// Shows the Agent tab and scrolls to one tool call's row, opening its run
/// first when finished runs are collapsed.
pub fn show_tool_call(
    mut output_view: Signal<OutputView>,
    agent: AgentSession,
    call_id: &ToolCallId,
) {
    output_view.set(OutputView::Agent);
    if let Some(key) = transcript::run_key_of(transcript::blocks(&agent.items.peek()), call_id) {
        let mut open_runs = agent.open_runs;
        open_runs.with_mut(|runs| {
            runs.insert(key);
        });
    }
    let id = tool_row_id(call_id);
    spawn(async move {
        tokio::time::sleep(ROW_RENDER_DELAY).await;
        js::scroll_into_view(&id);
    });
}

/// Shows the Agent tab at the call waiting for approval, if there is one.
pub fn show_approval(mut output_view: Signal<OutputView>, agent: AgentSession) {
    output_view.set(OutputView::Agent);
    if let Some(call_id) = agent.awaiting_approval() {
        show_tool_call(output_view, agent, &call_id);
    }
}

/// Looking at the Agent tab counts as having seen the latest turn.
pub fn use_mark_agent_seen(output_view: Signal<OutputView>, agent: AgentSession) {
    use_effect(move || {
        let mut unseen = agent.unseen;
        if output_view() == OutputView::Agent && unseen() {
            unseen.set(false);
        }
    });
}

/// Tool results that change the diagram (join paths, views, groups, notes,
/// profiles) apply once each, as their calls finish.
pub fn use_apply_tool_actions(
    project_id: String,
    projects: Signal<ProjectStateManager>,
    agent: AgentSession,
    diagram: &DiagramSession,
    mut output_view: Signal<OutputView>,
    mut toast: ToastState,
) {
    let diagram = *diagram;
    use_effect(move || {
        let calls: Vec<_> = agent
            .items
            .read()
            .iter()
            .filter_map(|item| match item {
                ChatItem::Tool {
                    call_id,
                    status: ToolStatus::Done(output),
                    ..
                } => output.ui.clone().map(|ui| (call_id.clone(), ui)),
                _ => None,
            })
            .collect();
        if calls.is_empty() {
            return;
        }
        let snapshot = projects
            .peek()
            .get_project(&project_id)
            .and_then(|project| project.schema().cloned());
        let (show, errors) = diagram.apply_new(calls, snapshot.as_ref());
        if show {
            output_view.set(OutputView::Diagram);
        }
        for error in errors {
            toast.warning(error);
        }
    });
}

/// Questions asked from the diagram's context menu (#212) go to the agent
/// with the selected tables as context.
pub fn use_diagram_questions(
    project_id: String,
    projects: Signal<ProjectStateManager>,
    settings: Signal<SettingsState>,
    model_lists: ModelLists,
    agent: AgentSession,
    diagram: &DiagramSession,
    mut output_view: Signal<OutputView>,
) {
    let diagram = *diagram;
    use_effect(move || {
        let mut ask = diagram.ask;
        let Some(request) = ask() else {
            return;
        };
        ask.set(None);
        let snapshot = projects
            .peek()
            .get_project(&project_id)
            .and_then(|project| project.schema().cloned())
            .unwrap_or_default();
        let context = selection_context(&snapshot, &request.tables);
        output_view.set(OutputView::Agent);
        let turn = turn_settings(&settings.peek(), &model_lists, &diagram);
        agent.send(projects, &project_id, request.prompt, Some(context), &turn);
        js::follow_agent_transcript();
    });
}

/// A statement waiting for approval is answered in the chat, so bring the
/// Agent tab up once for each new one (#128).
pub fn use_show_new_approvals(output_view: Signal<OutputView>, agent: AgentSession) {
    let mut shown_statement = use_signal(|| None::<ToolCallId>);
    use_effect(move || {
        let pending = agent.pending_statement().map(|(call_id, _)| call_id);
        if pending.is_some() && pending != *shown_statement.peek() {
            show_approval(output_view, agent);
        }
        shown_statement.set(pending);
    });
}

/// Connects to the project's database when the page opens, then loads its
/// schema. `loading` clears once that's done, either way.
pub fn use_connect_project(
    project_id: String,
    mut projects: Signal<ProjectStateManager>,
    mut loading: Signal<bool>,
    mut schema_error: Signal<Option<String>>,
    mut toast: ToastState,
) {
    use_effect(move || {
        let project_id = project_id.clone();
        spawn(async move {
            let project = projects.read().get_project(&project_id).cloned();
            let Some(mut project) = project else {
                loading.set(false);
                return;
            };

            if project.is_connected() {
                loading.set(false);
                return;
            }

            if project.connect().await.is_ok() {
                // Best-effort: a stale/missing schema cache doesn't block
                // using the connection, so a failure here is a warning, not
                // a hard error.
                if let Err(error) = project.refresh_schema().await {
                    schema_error.set(Some(error.to_string()));
                    toast.warning(format!("Could not fetch database schema: {error}"));
                } else {
                    schema_error.set(None);
                }
                projects.with_mut(|manager| manager.update_project(&project_id, project));
            }
            loading.set(false);
        });
    });
}
