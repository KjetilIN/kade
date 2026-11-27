//! The project page: the schema browser, the output canvas (query results,
//! agent transcript, diagram) and the composer, wired to the project's
//! query, agent and diagram sessions.

mod effects;

use dioxus::prelude::*;

use crate::agent::commands::{self, parse_slash_command, CommandOutcome};
use crate::agent::message::NoticeAction;
use crate::agent::{ApiKeySource, KadeAgentProvider, ModelSelection};
use crate::app::Route;
use crate::components::{
    js, AgentLock, ConfirmUnsafeQueryDialog, DeleteProjectDialog, InputMode, InputSection,
    InputSubmission, Nav, OutputCanvas, OutputView, SchemaBrowser,
};
use crate::contexts::a2ui::ModuleHost;
use crate::contexts::toast::use_toast;
use crate::contexts::{
    OpenSettingsRequest, ProviderKeyStatus, SettingsTarget, SettingsTargetRequest,
};
use crate::db::schema::JoinPath;
use crate::session::a2ui::{use_module_session, ModuleSession};
use crate::session::agent::{use_agent_session, AgentSession, TurnSettings};
use crate::session::diagram::{use_diagram_session, DiagramSession};
use crate::session::query::{use_query_session, ExecutionSettings};
use crate::session::ModelLists;
use crate::state::{
    HotkeyBindings, HotkeyCommand, HotkeyScope, ProjectStateManager, SettingsState,
};
use effects::{
    show_approval, use_apply_tool_actions, use_connect_project, use_diagram_questions,
    use_mark_agent_seen, use_run_module_queries, use_show_new_approvals,
};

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
        groups: diagram.layout.peek().groups.clone(),
    }
}

/// The approve/reject shortcut a statement waiting in the chat answers to,
/// if `event` is one: `Some(true)` approves, `Some(false)` rejects.
fn approval_shortcut(hotkeys: &HotkeyBindings, event: &KeyboardEvent) -> Option<bool> {
    let key = HotkeyBindings::event_key(event.key())?;
    let modifiers = event.modifiers();
    let command = hotkeys.command_for_key(
        HotkeyScope::AgentApproval,
        &key,
        modifiers.meta() || modifiers.ctrl(),
        modifiers.shift(),
        modifiers.alt(),
    );
    match command {
        Some(HotkeyCommand::ApproveAgentStatement) => Some(true),
        Some(HotkeyCommand::RejectAgentStatement) => Some(false),
        _ => None,
    }
}

/// Sends `text` to the agent, or runs it as a slash command (which never
/// reaches the agent: `/model` is handled by the composer as it's typed,
/// `/clear` here).
fn send_to_agent(
    text: String,
    project_id: &str,
    projects: Signal<ProjectStateManager>,
    turn: &TurnSettings,
    agent: AgentSession,
    modules: ModuleSession,
    mut output_view: Signal<OutputView>,
) {
    if let Some(parsed) = parse_slash_command(&text) {
        if commands::handle(parsed.command) == CommandOutcome::ClearConversation {
            output_view.set(OutputView::Agent);
            agent.clear();
            modules.clear();
        }
        return;
    }
    output_view.set(OutputView::Agent);
    agent.send(projects, project_id, text, None, turn);
    js::follow_agent_transcript();
}

#[component]
pub fn ProjectPage(id: String) -> Element {
    let mut projects = use_context::<Signal<ProjectStateManager>>();
    let settings = use_context::<Signal<SettingsState>>();
    let model_lists = use_context::<ModelLists>();
    let mut toast = use_toast();
    let navigator = use_navigator();
    let mut confirming_delete = use_signal(|| false);
    let query_session = use_query_session(projects);
    let schema_loading = use_signal(|| true);
    let schema_error = use_signal(|| None::<String>);
    let mut insert_request = use_signal(|| None::<String>);
    let mut output_view = use_signal(|| OutputView::Query);
    let agent = use_agent_session();
    let modules = use_module_session();
    let mut open_request = use_signal(|| None::<String>);
    let diagram = use_diagram_session(&id);
    let provider_keys = use_context::<ProviderKeyStatus>().0;
    let mut settings_target = use_context::<SettingsTargetRequest>().0;
    let open_settings_request = use_context::<OpenSettingsRequest>().0;

    use_mark_agent_seen(output_view, agent);
    use_apply_tool_actions(id.clone(), projects, agent, &diagram, output_view, toast);
    use_diagram_questions(
        id.clone(),
        projects,
        settings,
        model_lists,
        agent,
        &diagram,
        output_view,
    );
    use_show_new_approvals(output_view, agent);
    use_run_module_queries(id.clone(), projects, settings, agent, modules);
    let schema_id = id.clone();
    let module_schema = use_memo(move || {
        projects
            .read()
            .get_project(&schema_id)
            .and_then(|project| project.schema().cloned())
    });
    let (run_id, reply_id) = (id.clone(), id.clone());
    use_context_provider(move || ModuleHost {
        session: modules,
        schema: module_schema,
        profile: diagram.profile,
        agent_running: agent.running,
        open_sql: Callback::new(move |sql: String| open_request.set(Some(sql))),
        run_sql: Callback::new(move |sql: String| {
            output_view.set(OutputView::Query);
            let run = ExecutionSettings::from_settings(&settings.read());
            query_session.submit(&run_id, sql, run);
        }),
        reply: Callback::new(move |text: String| {
            let turn = turn_settings(&settings.read(), &model_lists, &diagram);
            send_to_agent(
                text,
                &reply_id,
                projects,
                &turn,
                agent,
                modules,
                output_view,
            );
        }),
        show_tables: Callback::new(move |(tables, caption): (Vec<String>, String)| {
            diagram.open_view(tables, caption, None, module_schema.peek().as_ref());
            output_view.set(OutputView::Diagram);
        }),
        show_join_path: Callback::new(move |path: JoinPath| {
            let mut join_path = diagram.join_path;
            join_path.set(Some(path));
            output_view.set(OutputView::Diagram);
        }),
    });

    let mut open_provider_settings = move |provider: KadeAgentProvider| {
        settings_target.set(Some(SettingsTarget::ProviderKey(provider)));
        open_settings_request.fire();
    };
    let agent_state = agent.turn_state();
    // Only the selected model's provider needs a key.
    let selected_provider = settings.read().selected().provider;
    let missing_key = (provider_keys().get(selected_provider) == ApiKeySource::Missing)
        .then_some(selected_provider);
    let agent_lock = AgentLock::new(&agent_state, missing_key);

    use_connect_project(id.clone(), projects, schema_loading, schema_error, toast);

    let project = projects.read().get_project(&id).map(|project| {
        (
            project.name().to_string(),
            project.is_connected(),
            project.database_name().to_string(),
            project.schema().cloned(),
        )
    });
    let Some((name, connected, database_name, schema)) = project else {
        return rsx! {
            div { class: "flex min-h-screen items-center justify-center bg-bg text-fg",
                "Project not found"
            }
        };
    };
    let (delete_id, confirm_id, rerun_id, submit_id) =
        (id.clone(), id.clone(), id.clone(), id.clone());

    rsx! {
        if confirming_delete() {
            DeleteProjectDialog {
                project_name: name.clone(),
                on_cancel: move |()| confirming_delete.set(false),
                on_confirm: move |()| {
                    let result = projects.with_mut(|manager| manager.delete_project(&delete_id));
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
        if let Some(pending) = (query_session.pending)() {
            ConfirmUnsafeQueryDialog {
                flagged: pending.flagged,
                on_cancel: move |()| query_session.cancel_pending(),
                on_confirm: move |()| query_session.confirm_pending(&confirm_id),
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
                let Some(approved) = approval_shortcut(&settings.read().hotkeys, &event) else {
                    return;
                };
                event.stop_propagation();
                event.prevent_default();
                agent.approve(call_id, approved);
            },
            Nav {
                project_id: id.clone(),
                project_name: name,
                connected,
                database_name,
                on_delete: move |()| confirming_delete.set(true),
            }
            div { class: "flex min-h-0 flex-1",
                SchemaBrowser {
                    project_id: id,
                    connected,
                    loading: schema_loading,
                    error: schema_error,
                    on_insert: move |text| insert_request.set(Some(text)),
                }
                OutputCanvas {
                    query: (query_session.query)(),
                    output: (query_session.output)(),
                    stats: (query_session.stats)(),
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
                    on_show_approval: move |()| show_approval(output_view, agent),
                    connected,
                    schema_loading: schema_loading(),
                    schema: schema.clone(),
                    on_rerun: move |corrected: String| {
                        let run = ExecutionSettings::from_settings(&settings.read());
                        query_session.submit(&rerun_id, corrected, run);
                    },
                }
            }
            InputSection {
                insert_request,
                open_request,
                schema,
                agent_lock,
                on_agent_stop: move |()| agent.stop(),
                on_open_settings: open_provider_settings,
                on_submit: move |input: InputSubmission| match input.mode {
                    InputMode::Agent => {
                        let turn = turn_settings(&settings.read(), &model_lists, &diagram);
                        send_to_agent(
                            input.value,
                            &submit_id,
                            projects,
                            &turn,
                            agent,
                            modules,
                            output_view,
                        );
                    }
                    InputMode::Sql => {
                        output_view.set(OutputView::Query);
                        let run = ExecutionSettings::from_settings(&settings.read());
                        query_session.submit(&submit_id, input.value, run);
                    }
                },
            }
        }
    }
}
