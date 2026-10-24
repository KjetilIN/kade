use std::time::{Duration, Instant};

use dioxus::prelude::*;

use super::agent_session::{use_agent_session, AgentSession, TurnSettings};
use super::diagram_session::{use_diagram_session, DiagramSession};
use super::ModelLists;
use crate::agent::commands::{self, parse_slash_command, CommandOutcome};
use crate::agent::core::{ApiKeySource, KadeAgentProvider, ModelSelection};
use crate::agent::message::{NoticeAction, ToolCallId};
use crate::agent::selection::selection_context;
use crate::agent::transcript::{self, Block, ChatItem, ToolStatus};
use crate::components::{
    follow_agent_transcript, tool_row_id, use_toast, AgentLock, ConfirmUnsafeQueryDialog,
    DeleteProjectDialog, InputModel, InputSection, InputSubmission, Nav, OpenSettingsRequest,
    OutputCanvas, OutputView, ProviderKeyStatus, QueryOutput, QueryStats, SchemaBrowser,
    SettingsTarget, SettingsTargetRequest,
};
use crate::db::driver::QueryError;
use crate::db::query_error;
use crate::sql::statements::{split_statements, statements_needing_confirmation};
use crate::state::{
    HotkeyBindings, HotkeyCommand, HotkeyScope, ProjectStateManager, SettingsState,
};
use crate::Route;

/// What an agent turn reads from settings and the project, captured when
/// the message is sent.
fn turn_settings(
    settings: &SettingsState,
    model_lists: &ModelLists,
    diagram: &DiagramSession,
) -> TurnSettings {
    TurnSettings {
        model: ModelSelection::resolve(&settings.selected(), &model_lists.0.read()),
        query_timeout: settings.query_timeout(),
        max_rows: settings.default_row_limit as usize,
        allow_destructive_queries: settings.allow_agent_destructive_queries,
        notes: diagram.notes.peek().notes.clone(),
    }
}

/// Shows the Agent tab and scrolls to one tool call's row, opening its run
/// first when finished runs are collapsed.
fn show_tool_call(mut output_view: Signal<OutputView>, agent: AgentSession, call_id: &ToolCallId) {
    output_view.set(OutputView::Agent);
    let run_key = transcript::blocks(&agent.items.peek())
        .into_iter()
        .find_map(|block| match block {
            Block::Run(run)
                if run.items.iter().any(
                    |item| matches!(item, ChatItem::Tool { call_id: id, .. } if id == call_id),
                ) =>
            {
                Some(run.key)
            }
            _ => None,
        });
    if let Some(key) = run_key {
        let mut open_runs = agent.open_runs;
        open_runs.with_mut(|runs| {
            runs.insert(key);
        });
    }
    let id = tool_row_id(call_id);
    spawn(async move {
        // After the Agent tab has rendered the row.
        tokio::time::sleep(Duration::from_millis(50)).await;
        document::eval(&format!(
            "document.getElementById({id:?})?.scrollIntoView({{block:'center'}})"
        ));
    });
}

/// Bundles the two settings-derived values `handle_input`/`execute_statements`
/// need, purely to keep their argument counts reasonable.
#[derive(Debug, Clone, Copy)]
struct ExecutionSettings {
    timeout: Duration,
    row_limit: usize,
}

/// A submission whose execution is on hold pending the #90 "run anyway?"
/// confirmation — carries everything `execute_statements` needs to resume
/// once confirmed.
#[derive(Debug, Clone)]
struct PendingExecution {
    full_submission: String,
    statements: Vec<String>,
    flagged: Vec<(usize, String)>,
    settings: ExecutionSettings,
}

fn handle_input(
    projects: Signal<ProjectStateManager>,
    project_id: String,
    output: Signal<QueryOutput>,
    stats: Signal<Option<QueryStats>>,
    mut pending_execution: Signal<Option<PendingExecution>>,
    input: &InputSubmission,
    settings: ExecutionSettings,
) {
    let statements = split_statements(&input.value);
    let flagged = statements_needing_confirmation(&statements);
    if flagged.is_empty() {
        execute_statements(
            projects,
            project_id,
            output,
            stats,
            input.value.clone(),
            statements,
            settings,
        );
    } else {
        pending_execution.set(Some(PendingExecution {
            full_submission: input.value.clone(),
            statements,
            flagged,
            settings,
        }));
    }
}

#[allow(clippy::too_many_arguments)]
fn execute_statements(
    mut projects: Signal<ProjectStateManager>,
    project_id: String,
    mut output: Signal<QueryOutput>,
    stats: Signal<Option<QueryStats>>,
    full_submission: String,
    statements: Vec<String>,
    settings: ExecutionSettings,
) {
    output.set(QueryOutput::message("Running query..."));

    spawn(async move {
        let project = projects.read().get_project(&project_id).cloned();
        let Some(mut project) = project else {
            output.set(QueryOutput::message("Project not found."));
            return;
        };

        let Some(rendered_output) = run_statements(
            &mut project,
            &full_submission,
            &statements,
            settings.timeout,
            settings.row_limit,
            stats,
        )
        .await
        else {
            output.set(QueryOutput::message("Nothing to run."));
            return;
        };

        projects.with_mut(|manager| manager.update_project(&project_id, project));
        output.set(rendered_output);
    });
}

/// Runs every statement in order, stopping at the first failure. Returns
/// `None` only when `statements` is empty (e.g. the submission was entirely
/// a comment) — nothing to report either way. The single-statement case
/// keeps its original wording ("Query failed: ...") for both success stats
/// and error messages; a genuinely multi-statement submission gets the
/// "Statement N ..." wording instead (#78).
// Captures a Dioxus `Signal` across an `.await`; Dioxus runs futures on a
// single-threaded local executor, so `Send` is never actually required here
// (same situation as `schema_browser::do_refresh`).
#[allow(clippy::future_not_send)]
async fn run_statements(
    project: &mut crate::state::ProjectState,
    full_submission: &str,
    statements: &[String],
    timeout: Duration,
    row_limit: usize,
    mut stats: Signal<Option<QueryStats>>,
) -> Option<QueryOutput> {
    if statements.is_empty() {
        return None;
    }

    let started = Instant::now();
    let mut last_rows: Vec<sqlx::postgres::PgRow> = Vec::new();
    let mut failure: Option<(usize, QueryError)> = None;

    for (index, stmt) in statements.iter().enumerate() {
        match project.query(stmt, timeout).await {
            Ok(rows) => last_rows = rows,
            Err(error) => {
                failure = Some((index, error));
                break;
            }
        }
    }
    let elapsed_ms = started.elapsed().as_millis();

    if let Some((index, error)) = failure {
        stats.set(None);
        let classified = query_error::classify(
            &error,
            full_submission,
            &statements[index],
            index + 1,
            statements.len(),
            index,
            project.schema(),
            project.username(),
        );
        return Some(QueryOutput::Error(classified));
    }

    stats.set(Some(QueryStats {
        row_count: last_rows.len(),
        elapsed_ms,
        statement_count: statements.len(),
    }));
    // Stats reflect every row the last statement actually returned; only
    // the rendered table is capped to the configured row limit (a future
    // real-pagination feature replaces this cap).
    let capped = &last_rows[..last_rows.len().min(row_limit)];
    Some(QueryOutput::from_rows(capped))
}

#[component]
pub fn ProjectPage(id: String) -> Element {
    let mut projects = use_context::<Signal<ProjectStateManager>>();
    let settings = use_context::<Signal<SettingsState>>();
    let model_lists = use_context::<ModelLists>();
    let mut toast = use_toast();
    let navigator = use_navigator();
    let mut confirming_delete = use_signal(|| false);
    let project_id = id.clone();
    let output = use_signal(|| QueryOutput::message("Run a SQL query to see results."));
    let stats = use_signal(|| None::<QueryStats>);
    let mut query = use_signal(String::new);
    let schema_loading = use_signal(|| true);
    let schema_error = use_signal(|| None::<String>);
    let mut insert_request = use_signal(|| None::<String>);
    let mut pending_execution = use_signal(|| None::<PendingExecution>);
    let mut output_view = use_signal(|| OutputView::Query);
    let agent = use_agent_session();
    let diagram = use_diagram_session(&id);
    let provider_keys = use_context::<ProviderKeyStatus>().0;
    let mut settings_target = use_context::<SettingsTargetRequest>().0;
    let mut open_settings_request = use_context::<OpenSettingsRequest>().0;

    // Looking at the Agent tab counts as having seen the latest turn.
    use_effect(move || {
        let mut unseen = agent.unseen;
        if output_view() == OutputView::Agent && unseen() {
            unseen.set(false);
        }
    });

    let mut open_provider_settings = move |provider: KadeAgentProvider| {
        settings_target.set(Some(SettingsTarget::ProviderKey(provider)));
        open_settings_request.with_mut(|request| *request = request.wrapping_add(1));
    };
    let mut show_approval = move || {
        output_view.set(OutputView::Agent);
        if let Some(call_id) = agent.awaiting_approval() {
            show_tool_call(output_view, agent, &call_id);
        }
    };
    // Tool results that change the diagram (join paths, views, groups,
    // notes, profiles) apply once each, as their calls finish.
    let actions_project = id.clone();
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
            .get_project(&actions_project)
            .and_then(|project| project.schema().cloned());
        let (show, errors) = diagram.apply_new(calls, snapshot.as_ref());
        if show {
            output_view.set(OutputView::Diagram);
        }
        for error in errors {
            toast.warning(error);
        }
    });
    // Questions asked from the diagram's context menu (#212).
    let ask_project = id.clone();
    use_effect(move || {
        let mut ask = diagram.ask;
        let Some(request) = ask() else {
            return;
        };
        ask.set(None);
        let snapshot = projects
            .peek()
            .get_project(&ask_project)
            .and_then(|project| project.schema().cloned())
            .unwrap_or_default();
        let context = selection_context(&snapshot, &request.tables);
        if let Some(prompt) = request.prompt {
            output_view.set(OutputView::Agent);
            let settings = turn_settings(&settings.peek(), &model_lists, &diagram);
            agent.send(projects, &ask_project, prompt, Some(context), &settings);
            follow_agent_transcript();
        } else {
            let mut attached = diagram.attached;
            let mut draft = diagram.agent_draft;
            attached.set(Some(context));
            draft.set(Some(String::new()));
        }
    });
    // A step of the agent's trail picked on the diagram (#211).
    use_effect(move || {
        let mut show_call = diagram.show_call;
        let Some(call_id) = show_call() else {
            return;
        };
        show_call.set(None);
        show_tool_call(output_view, agent, &call_id);
    });
    // A statement waiting for approval is answered in the chat, so bring
    // the Agent tab up once for each new one (#128).
    let mut shown_statement = use_signal(|| None::<ToolCallId>);
    use_effect(move || {
        let pending = agent.pending_statement().map(|(call_id, _)| call_id);
        if pending.is_some() && pending != *shown_statement.peek() {
            show_approval();
        }
        shown_statement.set(pending);
    });
    let agent_state = agent.turn_state();
    // Only the selected model's provider needs a key.
    let selected_provider = settings.read().selected().provider;
    let missing_key = (provider_keys().get(selected_provider) == ApiKeySource::Missing)
        .then_some(selected_provider);
    let agent_lock = AgentLock::new(&agent_state, missing_key);

    use_effect(move || {
        let project_id = project_id.clone();
        let mut projects = projects;
        let mut toast = toast;
        let mut schema_loading = schema_loading;
        let mut schema_error = schema_error;

        spawn(async move {
            let project = projects.read().get_project(&project_id).cloned();
            let Some(mut project) = project else {
                schema_loading.set(false);
                return;
            };

            if project.is_connected() {
                schema_loading.set(false);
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
            schema_loading.set(false);
        });
    });

    let project = projects.read().get_project(&id).map(|project| {
        (
            project.name().to_string(),
            project.is_connected(),
            project.database_name().to_string(),
            project.schema().cloned(),
        )
    });
    let project_id_for_input = id.clone();
    let project_id_for_delete = id.clone();
    let project_id_for_rerun = id.clone();

    match project {
        Some((name, connected, database_name, schema)) => rsx! {
            if confirming_delete() {
                DeleteProjectDialog {
                    project_name: name.clone(),
                    on_cancel: move |()| confirming_delete.set(false),
                    on_confirm: move |()| {
                        let result = projects
                            .with_mut(|manager| manager.delete_project(&project_id_for_delete));
                        confirming_delete.set(false);
                        match result {
                            Ok(()) => {
                                navigator.push(Route::Home {});
                            }
                            Err(error) => {
                                toast.error(format!("Could not delete project: {error}"));
                            }
                        }
                    },
                }
            }
            if let Some(pending) = pending_execution() {
                {
                    let project_id_for_confirm = project_id_for_input.clone();
                    rsx! {
                        ConfirmUnsafeQueryDialog {
                            flagged: pending.flagged.clone(),
                            on_cancel: move |()| pending_execution.set(None),
                            on_confirm: move |()| {
                                pending_execution.set(None);
                                execute_statements(
                                    projects,
                                    project_id_for_confirm.clone(),
                                    output,
                                    stats,
                                    pending.full_submission.clone(),
                                    pending.statements.clone(),
                                    pending.settings,
                                );
                            },
                        }
                    }
                }
            }
            div {
                class: "flex min-h-screen w-full flex-col overflow-hidden bg-bg text-fg",
                style: "height: 100vh;",
                // The approve/reject shortcuts for a statement waiting in the
                // chat. Keys bubble here before the app-wide dispatcher, so
                // ⌘N rejects while one is waiting instead of opening a new
                // project.
                onkeydown: move |event| {
                    let Some((call_id, _)) = agent.pending_statement() else {
                        return;
                    };
                    let Some(key) = HotkeyBindings::event_key(event.key()) else {
                        return;
                    };
                    let modifiers = event.modifiers();
                    let command = settings.read().hotkeys.command_for_key(
                        HotkeyScope::AgentApproval,
                        &key,
                        modifiers.meta() || modifiers.ctrl(),
                        modifiers.shift(),
                        modifiers.alt(),
                    );
                    let approved = match command {
                        Some(HotkeyCommand::ApproveAgentStatement) => true,
                        Some(HotkeyCommand::RejectAgentStatement) => false,
                        _ => return,
                    };
                    event.stop_propagation();
                    event.prevent_default();
                    agent.approve(call_id, approved);
                },
                Nav {
                    project_id: id,
                    project_name: name,
                    connected,
                    database_name,
                    on_delete: move |()| confirming_delete.set(true),
                }
                div { class: "flex min-h-0 flex-1",
                    SchemaBrowser {
                        project_id: project_id_for_input.clone(),
                        connected,
                        loading: schema_loading,
                        error: schema_error,
                        on_insert: move |text| insert_request.set(Some(text)),
                    }
                    OutputCanvas {
                        query: query(),
                        output: output(),
                        stats: stats(),
                        active_view: output_view,
                        agent_items: (agent.items)(),
                        agent_running: (agent.running)(),
                        agent_state,
                        agent_unseen: (agent.unseen)(),
                        agent_open_runs: agent.open_runs,
                        agent_collapse_tool_calls: settings.read().collapse_tool_calls,
                        agent_hotkeys: settings.read().hotkeys.clone(),
                        on_agent_approve: move |(call_id, approved)| agent.approve(call_id, approved),
                        on_agent_notice_action: move |action| match action {
                            NoticeAction::OpenProviderSettings(provider) => {
                                open_provider_settings(provider);
                            }
                        },
                        on_show_approval: move |()| show_approval(),
                        project_id: project_id_for_input.clone(),
                        connected,
                        schema_loading: schema_loading(),
                        schema: schema.clone(),
                        on_rerun: move |corrected: String| {
                            query.set(corrected.clone());
                            handle_input(
                                projects,
                                project_id_for_rerun.clone(),
                                output,
                                stats,
                                pending_execution,
                                &InputSubmission {
                                    value: corrected,
                                    model: InputModel::Sql,
                                },
                                ExecutionSettings {
                                    timeout: settings.read().query_timeout(),
                                    row_limit: settings.read().default_row_limit as usize,
                                },
                            );
                        },
                    }
                }
                InputSection {
                    insert_request,
                    schema,
                    agent_draft: diagram.agent_draft,
                    attachment: diagram.attached,
                    agent_lock,
                    on_agent_stop: move |()| agent.stop(),
                    on_open_settings: open_provider_settings,
                    on_submit: move |input: InputSubmission| {
                        if input.model == InputModel::Agent {
                            // Slash commands are never sent to the agent: `/model`
                            // is handled by the composer as it's typed, `/clear` here.
                            if let Some(parsed) = parse_slash_command(&input.value) {
                                if commands::handle(parsed.command)
                                    == CommandOutcome::ClearConversation
                                {
                                    output_view.set(OutputView::Agent);
                                    agent.clear();
                                }
                            } else {
                                output_view.set(OutputView::Agent);
                                let turn = turn_settings(&settings.read(), &model_lists, &diagram);
                                let mut attached = diagram.attached;
                                let context = attached.take();
                                agent.send(
                                    projects,
                                    &project_id_for_input,
                                    input.value,
                                    context,
                                    &turn,
                                );
                                follow_agent_transcript();
                            }
                            return;
                        }
                        query.set(input.value.clone());
                        output_view.set(OutputView::Query);
                        handle_input(
                            projects,
                            project_id_for_input.clone(),
                            output,
                            stats,
                            pending_execution,
                            &input,
                            ExecutionSettings {
                                timeout: settings.read().query_timeout(),
                                row_limit: settings.read().default_row_limit as usize,
                            },
                        );
                    },
                }
            }
        },
        None => rsx! {
            div {
                class: "flex min-h-screen items-center justify-center bg-bg text-fg",
                "Project not found"
            }
        },
    }
}
