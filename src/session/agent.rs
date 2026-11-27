//! Runs `KadeAgent` turns for the project page. The agent is taken out of
//! its signal for the length of a turn (no signal lock may be held across
//! an `.await`, see clippy.toml) and put back afterwards, the same way
//! `execute_statements` checks a project out and back in.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use dioxus::prelude::*;

use crate::agent::message::{AgentNotice, SelectionContext, ToolCallId};
use crate::agent::tools::effect::PermissionMode;
use crate::agent::tools::executor::ToolExecutor;
use crate::agent::tools::tool_types::ToolType;
use crate::agent::transcript::{self, ChatItem, ToolStatus, TurnState};
use crate::agent::{AgentConfig, AgentError, AgentEvent, KadeAgent, ModelSelection};
use crate::db::result::QueryOutput;
use crate::state::diagram::DomainGroup;
use crate::state::notes::Note;
use crate::state::ProjectStateManager;

/// Settings a turn reads, captured when the message is sent.
#[derive(Debug, Clone)]
pub struct TurnSettings {
    /// The selected model, resolved against the current model lists.
    pub model: ModelSelection,
    pub query_timeout: Duration,
    pub max_rows: usize,
    /// Settings > Agent: whether the agent's writes run without asking.
    pub allow_destructive_queries: bool,
    /// The project's saved table and column notes.
    pub notes: Vec<Note>,
    /// The diagram's named groups of tables.
    pub groups: Vec<DomainGroup>,
}

#[derive(Clone, Copy)]
pub struct AgentSession {
    /// `None` before the first message, and while a turn has it checked out.
    agent: Signal<Option<KadeAgent>>,
    pub items: Signal<Vec<ChatItem>>,
    pub running: Signal<bool>,
    /// The keys of runs the user opened after their turn ended.
    pub open_runs: Signal<HashSet<String>>,
    /// A turn ended and the user hasn't looked at the Agent tab since.
    pub unseen: Signal<bool>,
    /// Rows the agent read while checking its answer's modules, waiting to
    /// be handed to the module session (`use_run_module_queries`).
    pub module_rows: Signal<Vec<(String, QueryOutput)>>,
    /// The running turn's cancel flag, so Stop works while the agent is
    /// checked out.
    cancel: Signal<Option<Arc<AtomicBool>>>,
}

pub fn use_agent_session() -> AgentSession {
    AgentSession {
        agent: use_signal(|| None),
        items: use_signal(seeded_items),
        running: use_signal(|| false),
        open_runs: use_signal(HashSet::new),
        unseen: use_signal(|| false),
        module_rows: use_signal(Vec::new),
        cancel: use_signal(|| None),
    }
}

/// An e2e run can start with an answer already in the chat
/// (`KADE_E2E_AGENT_REPLY`), since the suite can't drive a real model.
#[cfg(feature = "e2e-testing")]
fn seeded_items() -> Vec<ChatItem> {
    std::env::var("KADE_E2E_AGENT_REPLY").map_or_else(
        |_| Vec::new(),
        |reply| {
            vec![
                ChatItem::User("Show me the categories".to_string()),
                ChatItem::Assistant(reply),
            ]
        },
    )
}

#[cfg(not(feature = "e2e-testing"))]
const fn seeded_items() -> Vec<ChatItem> {
    Vec::new()
}

impl AgentSession {
    pub fn turn_state(self) -> TurnState {
        transcript::turn_state(&self.items.read(), (self.running)())
    }

    /// The first `execute_statement` call waiting for approval, with its
    /// SQL, while no turn is running — what the approval card in the chat
    /// shows and the approve/reject shortcuts answer.
    pub fn pending_statement(self) -> Option<(ToolCallId, String)> {
        if (self.running)() {
            return None;
        }
        self.items.read().iter().find_map(|item| match item {
            ChatItem::Tool {
                call_id,
                name,
                args,
                status: ToolStatus::AwaitingApproval,
            } if name == ToolType::ExecuteStatement.name() => {
                Some((call_id.clone(), transcript::sql_of(args)?.to_string()))
            }
            _ => None,
        })
    }

    /// The first call waiting for the user's approval.
    pub fn awaiting_approval(self) -> Option<ToolCallId> {
        self.items.read().iter().find_map(|item| match item {
            ChatItem::Tool {
                call_id,
                status: ToolStatus::AwaitingApproval,
                ..
            } => Some(call_id.clone()),
            _ => None,
        })
    }

    /// Sends `text`, with any tables attached from the diagram, as a new
    /// user turn. Ignored while a turn is running.
    pub fn send(
        mut self,
        projects: Signal<ProjectStateManager>,
        project_id: &str,
        text: String,
        context: Option<SelectionContext>,
        settings: &TurnSettings,
    ) {
        if (self.running)() {
            return;
        }
        let selection = settings.model.clone();
        let existing = self.agent.write().take();
        let mut agent = if let Some(agent) = existing {
            agent
        } else {
            let driver = projects
                .read()
                .get_project(project_id)
                .map(|project| project.driver().clone());
            let Some(driver) = driver else {
                self.items.write().push(ChatItem::Notice(AgentNotice::alert(
                    "This project couldn't be found — it may have been moved or deleted.",
                )));
                return;
            };
            let tools = ToolExecutor::new(driver, settings.query_timeout, settings.max_rows);
            KadeAgent::new(selection.clone(), AgentConfig::default(), tools)
        };
        agent.refresh_api_key();
        agent.set_model(selection);
        agent.set_tool_limits(settings.query_timeout, settings.max_rows);
        agent.set_notes(settings.notes.clone());
        agent.set_groups(settings.groups.clone());
        agent.set_permission_mode(if settings.allow_destructive_queries {
            PermissionMode::AllowWrites
        } else {
            PermissionMode::AskBeforeWrite
        });

        self.items.write().push(ChatItem::User(text.clone()));
        if let Some(context) = context.clone() {
            self.items.write().push(ChatItem::Context(context));
        }
        self.start(&agent);
        spawn(async move {
            let result = agent
                .send(text, context, |event| self.on_event(event))
                .await;
            self.finish(agent, &result);
        });
    }

    /// The user's answer to a tool call waiting for approval.
    pub fn approve(mut self, call_id: ToolCallId, approved: bool) {
        if (self.running)() {
            return;
        }
        let Some(mut agent) = self.agent.write().take() else {
            return;
        };
        self.start(&agent);
        spawn(async move {
            let result = agent
                .resolve_approval(&call_id, approved, |event| self.on_event(event))
                .await;
            self.finish(agent, &result);
        });
    }

    /// Empties the transcript and the agent's history. Ignored while a turn
    /// is running, since the agent is checked out until it finishes.
    pub fn clear(mut self) {
        if (self.running)() {
            return;
        }
        if let Some(agent) = self.agent.write().as_mut() {
            agent.clear_conversation();
        }
        self.items.write().clear();
        self.open_runs.write().clear();
        self.unseen.set(false);
    }

    /// Stops the running turn at its next step.
    pub fn stop(self) {
        if let Some(cancel) = self.cancel.read().as_ref() {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// One event from the running turn: module rows are kept for the
    /// module session, everything else updates the transcript.
    fn on_event(mut self, event: AgentEvent) {
        match event {
            AgentEvent::ModuleRows(rows) => self.module_rows.write().extend(rows),
            event => self
                .items
                .with_mut(|items| transcript::apply_event(items, event)),
        }
    }

    fn start(mut self, agent: &KadeAgent) {
        self.cancel.set(Some(agent.cancel_handle()));
        self.running.set(true);
    }

    /// Puts the agent back and rebuilds the transcript from its history.
    fn finish(mut self, agent: KadeAgent, result: &Result<(), AgentError>) {
        // These fail before the turn starts, so history has neither the
        // message nor the error — keep the live items and add the error.
        if let Err(error @ (AgentError::NoModel(_) | AgentError::AwaitingApproval)) = result {
            self.items.write().push(ChatItem::Notice(error.notice()));
        } else {
            let mut items = transcript::from_history(agent.history().messages());
            for call_id in agent.awaiting_approval() {
                transcript::mark_awaiting_approval(&mut items, call_id);
            }
            self.items.set(items);
        }
        self.agent.set(Some(agent));
        self.cancel.set(None);
        self.running.set(false);
        self.unseen.set(true);
    }
}
