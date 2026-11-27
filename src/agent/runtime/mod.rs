//! `KadeAgent`: one agent whose loop Kade owns. rig is used only for the
//! provider call (`DynModel<Completion>`), not for its built-in agent loop.
//!
//! A turn runs as: record the user message → ask the model → record its
//! text and tool calls → run the calls the permission mode allows → repeat
//! until the model answers without calling a tool. A call that needs the
//! user's approval pauses the turn; `resolve_approval` resumes it.

mod config;
mod error;
mod events;
pub mod history;
pub mod message;
#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use rig::completion::{CompletionRequest, CompletionResponse};
use rig::driver::DynModel;
use rig::operation::Completion;

pub use config::AgentConfig;
pub use error::{missing_key_message, AgentError};
pub use events::AgentEvent;
use history::KadeAgentHistoryManager;
use message::{KadeAgentMessage, SelectionContext, ToolCallId};

use crate::agent::a2ui::{self, Segment};
use crate::agent::models::ModelSelection;
use crate::agent::tools::effect::{decide, PermissionDecision, PermissionMode};
use crate::agent::tools::executor::ToolExecutor;
use crate::agent::tools::output::ToolOutput;
use crate::agent::tools::tool_types::ToolType;
use crate::db::result::QueryOutput;
use crate::state::diagram::DomainGroup;
use crate::state::notes::Note;

/// How many times one turn sends the model back to fix its `a2ui`
/// modules before showing the answer as it is.
const MAX_MODULE_RETRIES: usize = 2;

/// A fresh id for one conversation; a cleared conversation gets a new one.
fn new_session_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// What checking an answer's `a2ui` modules found.
enum ModuleOutcome {
    /// Nothing to fix; the rows the modules' queries returned.
    Fine(Vec<(String, QueryOutput)>),
    Broken {
        draft: String,
        feedback: String,
    },
}

/// A tool call the model made, as the loop passes it around.
#[derive(Debug, Clone)]
struct PendingCall {
    id: ToolCallId,
    name: String,
    /// `None` for a tool Kade doesn't have.
    tool: Option<ToolType>,
    args: serde_json::Value,
}

impl PendingCall {
    fn new(id: ToolCallId, name: String, args: serde_json::Value) -> Self {
        Self {
            tool: ToolType::from_name(&name),
            id,
            name,
            args,
        }
    }

    fn unknown_tool_output(&self) -> ToolOutput {
        ToolOutput::error(format!("Unknown tool `{}`.", self.name))
    }
}

pub struct KadeAgent {
    selection: ModelSelection,
    api_key: Option<String>,
    /// `None` until the selected provider has an API key.
    model: Option<DynModel<Completion>>,
    /// Identifies this conversation to the provider (OpenCode Go caches
    /// prompts per session); renewed by `clear_conversation`.
    session_id: String,
    config: AgentConfig,
    history: KadeAgentHistoryManager,
    tools: ToolExecutor,
    /// Calls paused on `AgentEvent::ApprovalRequired`.
    awaiting_approval: Vec<PendingCall>,
    /// Set by `cancel`; the loop checks it between steps.
    cancelled: Arc<AtomicBool>,
}

impl KadeAgent {
    /// Loads the provider's API key itself (see
    /// [`KadeAgentProvider::load_api_key`]); without one, `send` fails with
    /// `AgentError::NoModel` until `set_api_key` is called.
    pub fn new(selection: ModelSelection, config: AgentConfig, tools: ToolExecutor) -> Self {
        let api_key = selection.provider.load_api_key();
        let session_id = new_session_id();
        let model = api_key
            .clone()
            .map(|key| build_model(&selection, key, &session_id));
        Self {
            selection,
            api_key,
            model,
            session_id,
            history: KadeAgentHistoryManager::new(config.max_context_chars),
            config,
            tools,
            awaiting_approval: Vec::new(),
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Switches provider/model — a no-op when nothing changed, so it's cheap
    /// to call before every turn.
    pub fn set_model(&mut self, selection: ModelSelection) {
        if selection == self.selection {
            return;
        }
        if selection.provider != self.selection.provider {
            self.api_key = selection.provider.load_api_key();
        }
        self.selection = selection;
        self.rebuild_model();
    }

    /// Uses `api_key` directly. The app goes through `refresh_api_key`.
    #[cfg(test)]
    pub fn set_api_key(&mut self, api_key: String) {
        self.api_key = Some(api_key);
        self.rebuild_model();
    }

    /// Re-reads the provider's key, so one saved in Settings since the agent
    /// was created applies to the next message.
    pub fn refresh_api_key(&mut self) {
        let api_key = self.selection.provider.load_api_key();
        self.apply_api_key(api_key);
    }

    /// Uses `api_key`, rebuilding the model only when it changed. Returns
    /// whether it did.
    fn apply_api_key(&mut self, api_key: Option<String>) -> bool {
        if api_key == self.api_key {
            return false;
        }
        self.api_key = api_key;
        self.rebuild_model();
        true
    }

    /// The project's saved notes, handed to the agent with tool results.
    pub fn set_notes(&mut self, notes: Vec<Note>) {
        self.tools.set_notes(notes);
    }

    /// The diagram's named groups of tables, for `read_groups`.
    pub fn set_groups(&mut self, groups: Vec<DomainGroup>) {
        self.tools.set_groups(groups);
    }

    /// Applies the current query timeout and row limit settings.
    pub const fn set_tool_limits(&mut self, query_timeout: std::time::Duration, max_rows: usize) {
        self.tools.set_limits(query_timeout, max_rows);
    }

    /// Asking before every write, or running writes straight away when the
    /// user allowed destructive queries.
    pub const fn set_permission_mode(&mut self, mode: PermissionMode) {
        self.config.permission_mode = mode;
    }

    #[cfg(test)]
    pub const fn selection(&self) -> &ModelSelection {
        &self.selection
    }

    /// Starts over: forgets every message, so the next turn sends the model
    /// no earlier context, and drops any calls waiting for approval.
    /// Empties the history and starts a new provider session.
    pub fn clear_conversation(&mut self) {
        self.history.clear();
        self.awaiting_approval.clear();
        self.session_id = new_session_id();
        if self.selection.provider.uses_sessions() {
            self.rebuild_model();
        }
    }

    pub const fn history(&self) -> &KadeAgentHistoryManager {
        &self.history
    }

    /// Stops the running turn at its next step. A model request already in
    /// flight still finishes; its result is discarded. The app cancels
    /// through `cancel_handle`, since a running turn holds `&mut self`.
    #[cfg(test)]
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    /// The calls the turn is paused on, waiting for the user's approval.
    pub fn awaiting_approval(&self) -> impl Iterator<Item = &ToolCallId> {
        self.awaiting_approval.iter().map(|call| &call.id)
    }

    /// A handle the UI can keep to cancel while `send` holds `&mut self`.
    pub fn cancel_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancelled)
    }

    /// Entry point for one user turn: records the message, then runs the loop.
    pub async fn send(
        &mut self,
        user_text: String,
        context: Option<SelectionContext>,
        mut events: impl FnMut(AgentEvent),
    ) -> Result<(), AgentError> {
        if !self.awaiting_approval.is_empty() {
            return Err(AgentError::AwaitingApproval);
        }
        if self.model.is_none() {
            return Err(AgentError::NoModel(self.selection.provider));
        }
        self.cancelled.store(false, Ordering::Relaxed);
        self.history.push(KadeAgentMessage::User {
            text: user_text,
            context,
        });
        self.finish_turn(&mut events).await
    }

    /// The user's answer to an `AgentEvent::ApprovalRequired`. Runs (or
    /// declines) the call, and resumes the turn once no calls are waiting.
    pub async fn resolve_approval(
        &mut self,
        call_id: &ToolCallId,
        approved: bool,
        mut events: impl FnMut(AgentEvent),
    ) -> Result<(), AgentError> {
        let index = self
            .awaiting_approval
            .iter()
            .position(|call| &call.id == call_id)
            .ok_or_else(|| AgentError::UnknownApproval(call_id.clone()))?;
        let call = self.awaiting_approval.remove(index);
        self.cancelled.store(false, Ordering::Relaxed);

        let output = if approved {
            self.execute(&call, &mut events).await
        } else {
            ToolOutput::error("The user declined this tool call.")
        };
        self.record_result(call, output, &mut events);

        if self.awaiting_approval.is_empty() {
            self.finish_turn(&mut events).await
        } else {
            Ok(())
        }
    }

    /// Runs the loop and reports how the turn ended.
    async fn finish_turn(&mut self, events: &mut impl FnMut(AgentEvent)) -> Result<(), AgentError> {
        let result = self.run_loop(events).await;
        if let Err(error) = &result {
            // Every call needs a result before the next request, or the
            // provider rejects the whole history.
            self.close_pending_calls(&error.to_string());
            let notice = error.notice();
            self.history.push(KadeAgentMessage::Error {
                notice: notice.clone(),
            });
            events(AgentEvent::Failed(notice));
        }
        result
    }

    /// Calls the model, runs any requested tools, and repeats until the model
    /// answers without tool calls or `max_iterations` is reached.
    async fn run_loop(&mut self, events: &mut impl FnMut(AgentEvent)) -> Result<(), AgentError> {
        let mut module_retries = 0;
        for _ in 0..self.config.max_iterations {
            self.check_cancelled()?;
            let request = self.build_request();
            let response = self.call_model(request).await?;
            self.check_cancelled()?;

            let outcome = self.check_modules(&response).await;
            // Stop pressed while the modules were checked: neither the
            // answer nor its rows are kept.
            self.check_cancelled()?;
            match outcome {
                ModuleOutcome::Broken { draft, feedback }
                    if module_retries < MAX_MODULE_RETRIES =>
                {
                    module_retries += 1;
                    self.history
                        .push(KadeAgentMessage::AssistantText { text: draft });
                    self.history
                        .push(KadeAgentMessage::UiFeedback { text: feedback });
                    continue;
                }
                ModuleOutcome::Fine(rows) if !rows.is_empty() => {
                    events(AgentEvent::ModuleRows(rows));
                }
                _ => {}
            }

            let calls = self.handle_response(&response, events)?;
            if calls.is_empty() {
                events(AgentEvent::TurnFinished);
                return Ok(());
            }

            for call in calls {
                self.check_cancelled()?;
                self.dispatch_tool(call, events).await;
            }
            if !self.awaiting_approval.is_empty() {
                return Ok(());
            }
        }
        Err(AgentError::IterationLimit(self.config.max_iterations))
    }

    /// System prompt, model-visible history and tool definitions. History
    /// always ends with a user message here (the prompt or tool results).
    fn build_request(&self) -> CompletionRequest {
        let mut history = self.history.to_request_history();
        let prompt = history
            .pop()
            .unwrap_or_else(|| rig::message::Message::user(""));
        let tools: Vec<_> = ToolType::ALL
            .into_iter()
            .filter(|tool| tool.offered_in(self.config.permission_mode))
            .map(ToolType::definition)
            .collect();
        CompletionRequest::new(prompt)
            .messages(history)
            .preamble(self.config.preamble())
            .tools(tools)
    }

    async fn call_model(
        &self,
        request: CompletionRequest,
    ) -> Result<CompletionResponse, AgentError> {
        let provider = self.selection.provider;
        let model = self.model.as_ref().ok_or(AgentError::NoModel(provider))?;
        model
            .call(request)
            .await
            .map_err(|error| AgentError::Provider(provider, Box::new(error)))
    }

    /// Checks a final answer's (no tool calls) `a2ui` modules: the rows
    /// they'll show when they check out, or the feedback that sends the
    /// model back to fix them.
    async fn check_modules(&mut self, response: &CompletionResponse) -> ModuleOutcome {
        if response.error.is_some() || response.tool_calls().next().is_some() {
            return ModuleOutcome::Fine(Vec::new());
        }
        let text = response.text();
        let mut errors = Vec::new();
        let mut rows = Vec::new();
        let mut number = 0;
        for segment in a2ui::split(&text) {
            if self.cancelled.load(Ordering::Relaxed) {
                break;
            }
            let Segment::Module { spec, .. } = segment else {
                continue;
            };
            number += 1;
            let found = match spec {
                Ok(spec) => {
                    let check = self.tools.check_module(&spec, &self.cancelled).await;
                    rows.extend(check.rows);
                    check.errors
                }
                Err(found) => found,
            };
            errors.extend(
                found
                    .into_iter()
                    .map(|error| format!("Module {number}: {error}")),
            );
        }
        if errors.is_empty() {
            ModuleOutcome::Fine(rows)
        } else {
            ModuleOutcome::Broken {
                feedback: a2ui::feedback(&errors),
                draft: text,
            }
        }
    }

    /// Records the response's text and tool calls in history and returns the
    /// tool calls to run.
    fn handle_response(
        &mut self,
        response: &CompletionResponse,
        events: &mut impl FnMut(AgentEvent),
    ) -> Result<Vec<PendingCall>, AgentError> {
        if let Some(message) = &response.error {
            return Err(AgentError::Refused(message.clone()));
        }

        let text = response.text();
        if !text.trim().is_empty() {
            self.history
                .push(KadeAgentMessage::AssistantText { text: text.clone() });
            events(AgentEvent::AssistantText(text));
        }

        let calls: Vec<_> = response
            .tool_calls()
            .map(|call| {
                PendingCall::new(
                    ToolCallId(call.id.wire().into_owned()),
                    call.function.name.to_string(),
                    serde_json::Value::Object(call.function.arguments.clone()),
                )
            })
            .collect();
        for call in &calls {
            self.history.push(KadeAgentMessage::ToolCall {
                id: call.id.clone(),
                name: call.name.clone(),
                args: call.args.clone(),
            });
        }
        Ok(calls)
    }

    /// Checks permission for the call, then runs it, denies it, or parks it
    /// until the user approves.
    async fn dispatch_tool(&mut self, call: PendingCall, events: &mut impl FnMut(AgentEvent)) {
        let Some(tool) = call.tool else {
            let output = call.unknown_tool_output();
            self.record_result(call, output, events);
            return;
        };

        let decision = if tool.needs_user_approval() {
            PermissionDecision::Ask
        } else {
            decide(tool.effect(&call.args), self.config.permission_mode)
        };
        match decision {
            PermissionDecision::Allow => {
                let output = self.execute(&call, events).await;
                self.record_result(call, output, events);
            }
            PermissionDecision::Deny => {
                let output = ToolOutput::error(
                    "This tool can change data, which isn't allowed in read-only mode.",
                );
                self.record_result(call, output, events);
            }
            PermissionDecision::Ask => {
                events(AgentEvent::ApprovalRequired {
                    call_id: call.id.clone(),
                    name: call.name.clone(),
                    args: call.args.clone(),
                });
                self.awaiting_approval.push(call);
            }
        }
    }

    async fn execute(
        &mut self,
        call: &PendingCall,
        events: &mut impl FnMut(AgentEvent),
    ) -> ToolOutput {
        events(AgentEvent::ToolCallStarted {
            call_id: call.id.clone(),
            name: call.name.clone(),
            args: call.args.clone(),
        });
        match call.tool {
            Some(tool) => self.tools.execute(tool, &call.args).await,
            None => call.unknown_tool_output(),
        }
    }

    fn record_result(
        &mut self,
        call: PendingCall,
        output: ToolOutput,
        events: &mut impl FnMut(AgentEvent),
    ) {
        events(AgentEvent::ToolCallFinished {
            call_id: call.id.clone(),
            output: output.clone(),
        });
        self.history.push(KadeAgentMessage::ToolResult {
            call_id: call.id,
            name: call.name,
            output,
        });
    }

    /// Answers every call still without a result with an error saying why.
    fn close_pending_calls(&mut self, reason: &str) {
        let pending: Vec<_> = self
            .history
            .pending_tool_calls()
            .into_iter()
            .map(|(id, name)| (id.clone(), name.to_string()))
            .collect();
        for (call_id, name) in pending {
            self.history.push(KadeAgentMessage::ToolResult {
                call_id,
                name,
                output: ToolOutput::error(format!("Not run: {reason}.")),
            });
        }
        self.awaiting_approval.clear();
    }

    fn check_cancelled(&self) -> Result<(), AgentError> {
        if self.cancelled.load(Ordering::Relaxed) {
            Err(AgentError::Cancelled)
        } else {
            Ok(())
        }
    }

    fn rebuild_model(&mut self) {
        self.model = self
            .api_key
            .clone()
            .map(|key| build_model(&self.selection, key, &self.session_id));
    }
}

fn build_model(
    selection: &ModelSelection,
    api_key: String,
    session_id: &str,
) -> DynModel<Completion> {
    selection
        .provider
        .build_model(&selection.model_id, selection.wire, api_key, session_id)
}
