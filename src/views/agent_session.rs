//! Runs `KadeAgent` turns for the project page. The agent is taken out of
//! its signal for the length of a turn (no signal lock may be held across
//! an `.await`, see clippy.toml) and put back afterwards, the same way
//! `execute_statements` checks a project out and back in.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use dioxus::prelude::*;

use crate::agent::core::{AgentConfig, AgentError, KadeAgent, ModelSelection};
use crate::agent::message::ToolCallId;
use crate::agent::tools::executor::ToolExecutor;
use crate::agent::transcript::{self, ChatItem};
use crate::state::ProjectStateManager;

/// Settings a turn reads, captured when the message is sent.
#[derive(Debug, Clone)]
pub struct TurnSettings {
    pub model_id: String,
    pub query_timeout: Duration,
    pub max_rows: usize,
}

#[derive(Clone, Copy)]
pub struct AgentSession {
    /// `None` before the first message, and while a turn has it checked out.
    agent: Signal<Option<KadeAgent>>,
    pub items: Signal<Vec<ChatItem>>,
    pub running: Signal<bool>,
    /// The running turn's cancel flag, so Stop works while the agent is
    /// checked out.
    cancel: Signal<Option<Arc<AtomicBool>>>,
}

pub fn use_agent_session() -> AgentSession {
    AgentSession {
        agent: use_signal(|| None),
        items: use_signal(Vec::new),
        running: use_signal(|| false),
        cancel: use_signal(|| None),
    }
}

impl AgentSession {
    /// Sends `text` as a new user turn. Ignored while a turn is running.
    pub fn send(
        mut self,
        projects: Signal<ProjectStateManager>,
        project_id: &str,
        text: String,
        settings: &TurnSettings,
    ) {
        if (self.running)() {
            return;
        }
        let Some(selection) = ModelSelection::for_model_id(&settings.model_id) else {
            self.items.write().push(ChatItem::Error(format!(
                "The model `{}` isn't available — pick another with /model.",
                settings.model_id
            )));
            return;
        };
        let existing = self.agent.write().take();
        let mut agent = if let Some(agent) = existing {
            agent
        } else {
            let driver = projects
                .read()
                .get_project(project_id)
                .map(|project| project.driver().clone());
            let Some(driver) = driver else {
                self.items
                    .write()
                    .push(ChatItem::Error("Project not found.".to_string()));
                return;
            };
            let tools = ToolExecutor::new(driver, settings.query_timeout, settings.max_rows);
            KadeAgent::new(selection.clone(), AgentConfig::default(), tools)
        };
        agent.refresh_api_key();
        agent.set_model(selection);
        agent.set_tool_limits(settings.query_timeout, settings.max_rows);

        self.items.write().push(ChatItem::User(text.clone()));
        self.start(&agent);
        spawn(async move {
            let mut items = self.items;
            let result = agent
                .send(text, |event| {
                    items.with_mut(|items| transcript::apply_event(items, event));
                })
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
            let mut items = self.items;
            let result = agent
                .resolve_approval(&call_id, approved, |event| {
                    items.with_mut(|items| transcript::apply_event(items, event));
                })
                .await;
            self.finish(agent, &result);
        });
    }

    /// Stops the running turn at its next step.
    pub fn stop(self) {
        if let Some(cancel) = self.cancel.read().as_ref() {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    fn start(mut self, agent: &KadeAgent) {
        self.cancel.set(Some(agent.cancel_handle()));
        self.running.set(true);
    }

    /// Puts the agent back and rebuilds the transcript from its history.
    fn finish(mut self, agent: KadeAgent, result: &Result<(), AgentError>) {
        match result {
            // These fail before the turn starts, so history has neither the
            // message nor the error — keep the live items and add the error.
            Err(error @ (AgentError::NoModel | AgentError::AwaitingApproval)) => {
                self.items.write().push(ChatItem::Error(error.to_string()));
            }
            _ => self
                .items
                .set(transcript::from_history(agent.history().messages())),
        }
        self.agent.set(Some(agent));
        self.cancel.set(None);
        self.running.set(false);
    }
}
