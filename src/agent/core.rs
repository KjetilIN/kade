//! `KadeAgent`: one agent whose loop Kade owns. rig is used only for the
//! provider call (`DynModel<Completion>`), not for its built-in agent loop.
//!
//! A turn runs as: record the user message → ask the model → record its
//! text and tool calls → run the calls the permission mode allows → repeat
//! until the model answers without calling a tool. A call that needs the
//! user's approval pauses the turn; `resolve_approval` resumes it.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use rig::completion::{CompletionRequest, CompletionResponse};
use rig::driver::DynModel;
use rig::operation::Completion;
use rig::providers::anthropic::Anthropic;

use crate::agent::history::KadeAgentHistoryManager;
use crate::agent::message::SelectionContext;
use crate::agent::message::{AgentNotice, KadeAgentMessage, NoticeAction, ToolCallId};
use crate::agent::models::{ModelRef, ProviderModels};
use crate::agent::openai;
use crate::agent::opencode;
#[cfg(test)]
use crate::agent::providers::find_model;
use crate::agent::providers::{curated_models, ModelWire};
use crate::agent::tools::effect::{decide, PermissionDecision, PermissionMode};
use crate::agent::tools::executor::ToolExecutor;
use crate::agent::tools::output::ToolOutput;
use crate::agent::tools::tool_types::ToolType;
use crate::secrets::{delete_credential, load_credential, save_credential, CredentialError};

const DEFAULT_SYSTEM_PROMPT: &str = "You are Kade's database assistant, connected to the \
user's Postgres database. Use read_schema to see which tables exist, read_table_columns to \
learn a table's columns before querying it, and select_query to answer questions with real \
data. Prefer small, targeted queries (LIMIT, \
aggregates). When you show SQL to the user, make it correct for Postgres. Be concise. \
Don't narrate your steps or announce which tool you're about to call: call tools without \
commentary, and only write text for the final answer or when you need to ask the user \
something. The user also sees the schema as a diagram: use find_join_path before joining \
across several tables, show_in_diagram to draw a few tables in the chat when a picture answers best, and propose_note to \
save a fact you verified about a table for later conversations. The user can organise \
tables into named groups and pin notes to tables and columns: when they mention a group or \
domain by name, call read_groups; call read_notes to check what's been noted, and when a \
note informs your answer, say so. For questions about data quality or what the data \
looks like, call profile_schema first and answer from its summary; it already checks every \
table, so only run your own queries to dig into one specific finding.";

/// Appended to the system prompt in read-only mode.
const READ_ONLY_PROMPT: &str = "You can't change the database. When the user asks for a \
change, write the SQL (INSERT, UPDATE, DELETE or DDL) for them to run themselves in the \
query editor, and say that you can't run it.";

/// Appended to the system prompt by default: writes wait for approval.
const ASK_BEFORE_WRITE_PROMPT: &str = "To change data or the schema, call \
execute_statement with one statement. The user sees the exact SQL and approves every call. \
If they decline, don't run the same statement again — ask what they want instead.";

/// Appended to the system prompt when the user allowed destructive queries.
const ALLOW_WRITES_PROMPT: &str = "To change data or the schema, call execute_statement \
with one statement. It runs straight away without asking the user, so only run changes \
they clearly asked for, and confirm in chat first before deleting data or dropping \
anything.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KadeAgentProvider {
    Anthropic,
    /// opencode.ai's subscription gateway to open coding models. It serves
    /// some models over Chat Completions and others over Messages.
    OpenCodeGo,
    /// OpenAI's own models, over its Responses API.
    OpenAi,
}

impl KadeAgentProvider {
    pub const ALL: [Self; 3] = [Self::Anthropic, Self::OpenCodeGo, Self::OpenAi];

    /// Maps a provider name from the catalog in `providers.rs`.
    pub fn from_catalog_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|provider| provider.display_name() == name)
    }

    /// Stable short id: the key for this provider in settings and the model
    /// cache, and the prefix of its settings page's element ids.
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenCodeGo => "opencode-go",
            Self::OpenAi => "openai",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|provider| provider.slug() == slug)
    }

    /// The wire a model of this provider is called over when neither its
    /// live listing nor the catalog says otherwise.
    pub const fn default_wire(self) -> ModelWire {
        match self {
            Self::Anthropic => ModelWire::Anthropic,
            Self::OpenCodeGo => ModelWire::OpenAiChat,
            Self::OpenAi => ModelWire::OpenAiResponses,
        }
    }

    /// The name shown to the user; also the provider's catalog name.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Anthropic => "Anthropic",
            Self::OpenCodeGo => "OpenCode Go",
            Self::OpenAi => "OpenAI",
        }
    }

    /// Environment variable checked before the OS credential store.
    pub const fn api_key_env_var(self) -> &'static str {
        match self {
            Self::Anthropic => "ANTHROPIC_API_KEY",
            Self::OpenCodeGo => "OPENCODE_API_KEY",
            Self::OpenAi => "OPENAI_API_KEY",
        }
    }

    /// Credential-store id the API key is saved under.
    pub(crate) const fn credential_id(self) -> &'static str {
        match self {
            Self::Anthropic => "agent-provider:anthropic",
            Self::OpenCodeGo => "agent-provider:opencode-go",
            Self::OpenAi => "agent-provider:openai",
        }
    }

    /// The API key from the environment, else the OS credential store.
    pub fn load_api_key(self) -> Option<String> {
        std::env::var(self.api_key_env_var())
            .ok()
            .filter(|key| !key.is_empty())
            .or_else(|| load_credential(self.credential_id()).ok())
    }

    pub fn save_api_key(self, api_key: &str) -> Result<(), CredentialError> {
        save_credential(self.credential_id(), api_key)
    }

    pub fn delete_api_key(self) -> Result<(), CredentialError> {
        delete_credential(self.credential_id())
    }

    /// Whether a key is saved in the OS credential store (ignoring the
    /// environment).
    pub fn has_stored_api_key(self) -> bool {
        load_credential(self.credential_id()).is_ok()
    }

    /// Where the key `load_api_key` would use comes from.
    pub fn api_key_source(self) -> ApiKeySource {
        let env_key = std::env::var(self.api_key_env_var()).ok();
        ApiKeySource::resolve(env_key.as_deref(), self.has_stored_api_key())
    }

    /// Whether requests carry the conversation's session id, so a new
    /// conversation needs a rebuilt model.
    const fn uses_sessions(self) -> bool {
        matches!(self, Self::OpenCodeGo)
    }

    /// `session_id` names the conversation, for providers that cache
    /// prompts per session.
    fn build_model(
        self,
        selection: &ModelSelection,
        api_key: String,
        session_id: &str,
    ) -> DynModel<Completion> {
        let model_id = selection.model_id.as_str();
        match self {
            Self::Anthropic => Anthropic::new(api_key).completion(model_id).erase(),
            Self::OpenCodeGo => {
                opencode::build_model(selection.wire, model_id, api_key, session_id)
            }
            Self::OpenAi => openai::build_model(model_id, api_key),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiKeySource {
    /// The provider's environment variable, which wins over a saved key.
    Environment,
    Keychain,
    Missing,
}

impl ApiKeySource {
    /// Mirrors `load_api_key`'s precedence: a non-empty environment
    /// variable, then a saved key.
    pub fn resolve(env_key: Option<&str>, stored: bool) -> Self {
        if env_key.is_some_and(|key| !key.is_empty()) {
            Self::Environment
        } else if stored {
            Self::Keychain
        } else {
            Self::Missing
        }
    }
}

/// Where each provider's key comes from, indexed by provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderKeySources([ApiKeySource; KadeAgentProvider::ALL.len()]);

impl ProviderKeySources {
    /// Reads every provider's key source now.
    pub fn load() -> Self {
        Self(KadeAgentProvider::ALL.map(KadeAgentProvider::api_key_source))
    }

    pub const fn get(self, provider: KadeAgentProvider) -> ApiKeySource {
        self.0[provider as usize]
    }

    pub const fn set(&mut self, provider: KadeAgentProvider, source: ApiKeySource) {
        self.0[provider as usize] = source;
    }
}

/// Cleans up a pasted API key: surrounding whitespace is dropped, an empty
/// key or one with whitespace inside is rejected.
pub fn validate_api_key(input: &str) -> Result<String, &'static str> {
    let key = input.trim();
    if key.is_empty() {
        Err("Paste an API key first.")
    } else if key.contains(char::is_whitespace) {
        Err("An API key can't contain spaces or line breaks.")
    } else {
        Ok(key.to_string())
    }
}

/// Provider and model always change together, so they're one value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSelection {
    pub provider: KadeAgentProvider,
    pub model_id: String,
    pub wire: ModelWire,
}

impl ModelSelection {
    /// The selection for `model`. Its wire comes from the provider's current
    /// list (live or cached), else the catalog, else the provider's default —
    /// so a model the provider no longer lists still resolves.
    pub fn resolve(model: &ModelRef, lists: &[ProviderModels]) -> Self {
        let wire = lists
            .iter()
            .find(|list| list.provider == model.provider)
            .and_then(|list| list.find(&model.id))
            .map(|entry| entry.wire)
            .or_else(|| {
                curated_models(model.provider)
                    .iter()
                    .find(|curated| curated.id == model.id)
                    .map(|curated| curated.wire)
            })
            .unwrap_or_else(|| model.provider.default_wire());
        Self {
            provider: model.provider,
            model_id: model.id.clone(),
            wire,
        }
    }

    /// The selection for a catalog model id, whichever provider lists it
    /// first; `None` for an id the catalog doesn't know.
    #[cfg(test)]
    pub fn for_model_id(model_id: &str) -> Option<Self> {
        let (provider, model) = find_model(model_id)?;
        Some(Self {
            provider: KadeAgentProvider::from_catalog_name(provider.name)?,
            model_id: model_id.to_string(),
            wire: model.wire,
        })
    }
}

#[derive(Debug, Clone)]
pub struct AgentConfig {
    /// Max model calls per user turn, so a looping model can't run forever.
    pub max_iterations: usize,
    pub system_prompt: String,
    pub permission_mode: PermissionMode,
    /// Budget passed to the history manager.
    pub max_context_chars: usize,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            max_iterations: 25,
            system_prompt: DEFAULT_SYSTEM_PROMPT.to_string(),
            permission_mode: PermissionMode::ReadOnly,
            max_context_chars: 200_000,
        }
    }
}

/// What the loop reports to the UI while a turn runs.
#[derive(Debug, Clone)]
pub enum AgentEvent {
    /// The model's full text for one step (not streamed yet).
    AssistantText(String),
    ToolCallStarted {
        call_id: ToolCallId,
        name: String,
        args: serde_json::Value,
    },
    ToolCallFinished {
        call_id: ToolCallId,
        output: ToolOutput,
    },
    /// The turn is paused until `resolve_approval` is called for this call.
    ApprovalRequired {
        call_id: ToolCallId,
        name: String,
        args: serde_json::Value,
    },
    TurnFinished,
    /// The turn ended early; also recorded in history.
    Failed(AgentNotice),
}

#[derive(Debug)]
pub enum AgentError {
    /// No model is set up yet: this provider has no API key.
    NoModel(KadeAgentProvider),
    Provider(KadeAgentProvider, Box<rig::ProviderError>),
    /// The provider reported the turn failed (e.g. a refusal).
    Refused(String),
    Cancelled,
    IterationLimit(usize),
    /// A new message was sent while tool calls still await approval.
    AwaitingApproval,
    UnknownApproval(ToolCallId),
}

impl fmt::Display for AgentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoModel(provider) => {
                let name = provider.display_name();
                write!(
                    f,
                    "No {name} API key — add one in Settings → Providers → {name}."
                )
            }
            Self::Provider(_, error) => write!(f, "{error}"),
            Self::Refused(message) => write!(f, "the model ended the turn: {message}"),
            Self::Cancelled => write!(f, "cancelled"),
            Self::IterationLimit(limit) => {
                write!(f, "stopped after {limit} steps without a final answer")
            }
            Self::AwaitingApproval => write!(f, "approve or deny the pending tool calls first"),
            Self::UnknownApproval(id) => write!(f, "no pending tool call with id {}", id.0),
        }
    }
}

impl std::error::Error for AgentError {}

impl AgentError {
    /// What the user sees when a turn ends with this error. `Display` stays
    /// the developer-facing text (logs, and the result sent for unfinished
    /// tool calls).
    pub fn notice(&self) -> AgentNotice {
        match self {
            Self::NoModel(provider) => AgentNotice::alert(missing_key_message(*provider))
                .with_action(NoticeAction::OpenProviderSettings(*provider)),
            Self::Provider(provider, error) => provider_notice(*provider, error),
            Self::Refused(reason) => {
                AgentNotice::notice(format!("The model stopped here: {reason}"))
            }
            Self::Cancelled => AgentNotice::soft("Cancelled."),
            Self::IterationLimit(limit) => AgentNotice::notice(format!(
                "Stopped after {limit} steps without reaching an answer — try a narrower question."
            )),
            Self::AwaitingApproval => AgentNotice::notice(
                "Approve or deny the pending step above before sending a new message.",
            ),
            Self::UnknownApproval(_) => {
                AgentNotice::notice("That approval has expired — ask again if you still need it.")
            }
        }
    }
}

/// The kinds of provider failure the user can do something about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProviderFailure {
    InvalidKey,
    RateLimited,
    Overloaded,
    Network,
    Other,
}

/// Sorts a provider failure by its HTTP status and the provider's error
/// code. The code matters too: Anthropic can report `overloaded_error`
/// inside a reply that isn't a 529.
fn classify_provider_failure(
    kind: rig::ErrorKind,
    status: Option<u16>,
    code: Option<&str>,
) -> ProviderFailure {
    match (status, code) {
        (Some(401 | 403), _) | (_, Some("authentication_error" | "permission_error")) => {
            ProviderFailure::InvalidKey
        }
        (Some(429), _) | (_, Some("rate_limit_error")) => ProviderFailure::RateLimited,
        (Some(503 | 529), _) | (_, Some("overloaded_error")) => ProviderFailure::Overloaded,
        _ if kind == rig::ErrorKind::Http => ProviderFailure::Network,
        _ => ProviderFailure::Other,
    }
}

/// What to show when `provider` has no API key yet.
pub fn missing_key_message(provider: KadeAgentProvider) -> String {
    format!(
        "No {} API key yet — add one to use Agent mode.",
        provider.display_name()
    )
}

fn provider_notice(provider: KadeAgentProvider, error: &rig::ProviderError) -> AgentNotice {
    let name = provider.display_name();
    let failure = if matches!(error, rig::ProviderError::InvalidAuthentication(_)) {
        ProviderFailure::InvalidKey
    } else {
        let report = error.report();
        classify_provider_failure(report.kind, report.http_status, report.code.as_deref())
    };
    match failure {
        ProviderFailure::InvalidKey => AgentNotice::alert(format!(
            "{name} rejected the request — the saved key looks invalid. Check it in Settings."
        ))
        .with_action(NoticeAction::OpenProviderSettings(provider)),
        ProviderFailure::RateLimited => AgentNotice::alert(format!(
            "Hit {name}'s rate limit — wait a moment and try again."
        )),
        ProviderFailure::Overloaded => AgentNotice::alert(format!(
            "{name} is temporarily overloaded — try again shortly."
        )),
        ProviderFailure::Network => AgentNotice::alert(format!(
            "Couldn't reach {name} — check your connection and try again."
        )),
        ProviderFailure::Other => AgentNotice::alert(error.to_string()),
    }
}

/// A tool call the model made, as the loop passes it around.
#[derive(Debug, Clone)]
struct PendingCall {
    id: ToolCallId,
    name: String,
    args: serde_json::Value,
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
        let session_id = opencode::new_session_id();
        let model = api_key
            .clone()
            .map(|key| selection.provider.build_model(&selection, key, &session_id));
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

    // Keys come from `refresh_api_key` in the app; kept for callers that
    // hold a key directly (and the tests).
    #[allow(dead_code)]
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

    /// Applies the current query timeout and row limit settings.
    /// The project's saved notes, handed to the agent with tool results.
    pub fn set_notes(&mut self, notes: Vec<crate::state::notes::Note>) {
        self.tools.set_notes(notes);
    }

    /// The diagram's named groups of tables, for `read_groups`.
    pub fn set_groups(&mut self, groups: Vec<crate::state::diagram::DomainGroup>) {
        self.tools.set_groups(groups);
    }

    pub const fn set_tool_limits(&mut self, query_timeout: std::time::Duration, max_rows: usize) {
        self.tools.set_limits(query_timeout, max_rows);
    }

    /// Asking before every write, or running writes straight away when the
    /// user allowed destructive queries.
    pub const fn set_permission_mode(&mut self, mode: PermissionMode) {
        self.config.permission_mode = mode;
    }

    #[allow(dead_code)]
    pub const fn selection(&self) -> &ModelSelection {
        &self.selection
    }

    /// Starts over: forgets every message, so the next turn sends the model
    /// no earlier context, and drops any calls waiting for approval.
    /// Empties the history and starts a new provider session.
    pub fn clear_conversation(&mut self) {
        self.history.clear();
        self.awaiting_approval.clear();
        self.session_id = opencode::new_session_id();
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
    #[allow(dead_code)]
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
        for _ in 0..self.config.max_iterations {
            self.check_cancelled()?;
            let request = self.build_request();
            let response = self.call_model(request).await?;
            self.check_cancelled()?;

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
        let mode = self.config.permission_mode;
        let write_policy = match mode {
            PermissionMode::ReadOnly => READ_ONLY_PROMPT,
            PermissionMode::AskBeforeWrite => ASK_BEFORE_WRITE_PROMPT,
            PermissionMode::AllowWrites => ALLOW_WRITES_PROMPT,
        };
        let tools = ToolType::ALL
            .into_iter()
            .filter(|tool| tool.offered_in(mode))
            .map(ToolType::definition)
            .collect();
        CompletionRequest::new(prompt)
            .messages(history)
            .preamble(format!("{}\n\n{write_policy}", self.config.system_prompt))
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
            .map(|call| PendingCall {
                id: ToolCallId(call.id.wire().into_owned()),
                name: call.function.name.to_string(),
                args: serde_json::Value::Object(call.function.arguments.clone()),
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
        let Some(tool) = ToolType::from_name(&call.name) else {
            let output = ToolOutput::error(format!("Unknown tool `{}`.", call.name));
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
        match ToolType::from_name(&call.name) {
            Some(tool) => self.tools.execute(tool, &call.args).await,
            None => ToolOutput::error(format!("Unknown tool `{}`.", call.name)),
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
        self.model = self.api_key.clone().map(|key| {
            self.selection
                .provider
                .build_model(&self.selection, key, &self.session_id)
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::time::Duration;

    use rig::message::{AssistantContent, Message, ToolName, UserContent};
    use rig::test_utils::{MockCompletionModel, MockTurn};
    use serde_json::json;

    use super::*;
    use crate::agent::message::NoticeTier;
    use crate::agent::providers::PROVIDERS;
    use crate::db::driver::SqlDriver;

    /// An agent on a scripted model. Its tools hold a driver that never
    /// connected, so these tests only script calls that fail before the
    /// database would be reached.
    fn agent(model: &MockCompletionModel, config: AgentConfig) -> KadeAgent {
        KadeAgent {
            selection: ModelSelection {
                provider: KadeAgentProvider::Anthropic,
                model_id: "test-model".into(),
                wire: ModelWire::Anthropic,
            },
            api_key: None,
            model: Some(model.clone().erase()),
            session_id: "test-session".into(),
            history: KadeAgentHistoryManager::new(config.max_context_chars),
            config,
            tools: ToolExecutor::new(SqlDriver::disconnected(), Duration::from_secs(1), 50),
            awaiting_approval: Vec::new(),
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    async fn send(agent: &mut KadeAgent, text: &str) -> (Result<(), AgentError>, Vec<AgentEvent>) {
        let mut events = Vec::new();
        let result = agent
            .send(text.into(), None, |event| events.push(event))
            .await;
        (result, events)
    }

    fn tool_call(id: &str, name: &str, args: serde_json::Value) -> AssistantContent {
        AssistantContent::tool_call(id, ToolName::new(name).unwrap(), args)
    }

    /// The tool results in the last message of `request`.
    fn last_tool_results(request: &CompletionRequest) -> Vec<&rig::message::ToolResult> {
        let Some(Message::User { content }) = request.chat_history.last() else {
            panic!("expected the request to end with a user turn");
        };
        content
            .iter()
            .filter_map(|part| match part {
                UserContent::ToolResult(result) => Some(result),
                _ => None,
            })
            .collect()
    }

    #[tokio::test]
    async fn a_text_answer_finishes_the_turn() {
        let model = MockCompletionModel::text("There are 3 tables.");
        let mut agent = agent(&model, AgentConfig::default());

        let (result, events) = send(&mut agent, "how many tables?").await;

        assert!(result.is_ok());
        assert!(
            matches!(&events[..], [AgentEvent::AssistantText(text), AgentEvent::TurnFinished]
            if text == "There are 3 tables.")
        );
        assert!(matches!(
            agent.history().messages(),
            [
                KadeAgentMessage::User { .. },
                KadeAgentMessage::AssistantText { .. }
            ]
        ));
        assert_eq!(model.request_count(), 1);
    }

    /// A whole turn over OpenAI's Responses wire, with the HTTP layer
    /// scripted: the model calls a tool, gets its result back, and answers.
    #[tokio::test]
    async fn an_openai_turn_runs_tools_like_any_other_provider() {
        use rig::http_client::DynHttpClient;
        use rig::test_utils::{MockHttpResponse, SequencedHttpClient};

        use crate::agent::openai::tests::{text_reply, tool_call_reply};

        let http = SequencedHttpClient::new([
            MockHttpResponse::success(tool_call_reply("call_1", "read_schema", "{}")),
            MockHttpResponse::success(text_reply("There are no tables I can see.")),
        ]);
        let selection = ModelSelection::for_model_id("gpt-6-sol").unwrap();
        assert_eq!(selection.provider, KadeAgentProvider::OpenAi);
        let unused = MockCompletionModel::text("unused");
        let mut agent = agent(&unused, AgentConfig::default());
        agent.selection = selection;
        agent.model = Some(crate::agent::openai::build_model_on(
            DynHttpClient::new(http.clone()),
            "gpt-6-sol",
            "sk-test".into(),
        ));

        let (result, events) = send(&mut agent, "what tables are there?").await;

        assert!(result.is_ok(), "{result:?}");
        assert!(events.iter().any(|event| matches!(event,
            AgentEvent::ToolCallStarted { name, .. } if name == "read_schema")));
        assert!(events.iter().any(|event| matches!(event,
            AgentEvent::AssistantText(text) if text == "There are no tables I can see.")));
        assert!(matches!(events.last(), Some(AgentEvent::TurnFinished)));

        let requests = http.requests();
        assert_eq!(requests.len(), 2);
        assert!(requests
            .iter()
            .all(|request| request.uri == "https://api.openai.com/v1/responses"));
        // The tool's result goes back paired with the model's call.
        let second: serde_json::Value = serde_json::from_slice(&requests[1].body).unwrap();
        let output = second["input"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["type"] == "function_call_output")
            .expect("the tool result is sent back");
        assert_eq!(output["call_id"], "call_1");
    }

    #[tokio::test]
    async fn the_request_carries_the_system_prompt_and_tools() {
        let model = MockCompletionModel::text("hi");
        let mut agent = agent(&model, AgentConfig::default());

        send(&mut agent, "hello").await.0.unwrap();

        let request = &model.requests()[0];
        let preamble = request.system_instructions().unwrap();
        assert!(preamble.starts_with(DEFAULT_SYSTEM_PROMPT));
        assert!(preamble.ends_with(READ_ONLY_PROMPT));
        assert_eq!(request.tools.len(), ToolType::ALL.len() - 1);
        assert!(matches!(
            request.chat_history.last(),
            Some(Message::User { .. })
        ));
    }

    #[tokio::test]
    async fn a_failed_tool_call_is_sent_back_and_the_loop_continues() {
        let model = MockCompletionModel::from_turns([
            MockTurn::tool_call("a", "drop_everything", json!({})),
            MockTurn::text("That tool doesn't exist."),
        ]);
        let mut agent = agent(&model, AgentConfig::default());

        let (result, events) = send(&mut agent, "clean up").await;

        assert!(result.is_ok());
        assert!(events.iter().any(|event| matches!(event,
            AgentEvent::ToolCallFinished { output, .. } if output.is_error)));
        assert!(matches!(events.last(), Some(AgentEvent::TurnFinished)));

        let requests = model.requests();
        assert_eq!(requests.len(), 2);
        let results = last_tool_results(&requests[1]);
        assert_eq!(results.len(), 1);
        assert!(results[0].is_error);
    }

    #[tokio::test]
    async fn non_read_sql_is_refused_without_reaching_the_database() {
        let model = MockCompletionModel::from_turns([
            MockTurn::tool_call("a", "select_query", json!({ "sql": "DROP TABLE users" })),
            MockTurn::text("I can't do that."),
        ]);
        let mut agent = agent(&model, AgentConfig::default());

        let (result, events) = send(&mut agent, "drop users").await;

        assert!(result.is_ok());
        assert!(events.iter().any(|event| matches!(event,
            AgentEvent::ToolCallStarted { name, .. } if name == "select_query")));
        let requests = model.requests();
        let results = last_tool_results(&requests[1]);
        assert!(results[0].is_error);
    }

    #[tokio::test]
    async fn every_call_in_one_response_gets_a_result() {
        let model = MockCompletionModel::from_turns([
            MockTurn::from_contents([
                tool_call("a", "unknown_one", json!({})),
                tool_call("b", "unknown_two", json!({})),
            ]),
            MockTurn::text("done"),
        ]);
        let mut agent = agent(&model, AgentConfig::default());

        send(&mut agent, "go").await.0.unwrap();

        assert_eq!(last_tool_results(&model.requests()[1]).len(), 2);
        assert!(agent.history().pending_tool_calls().is_empty());
    }

    #[tokio::test]
    async fn the_iteration_limit_fails_the_turn() {
        let model = MockCompletionModel::from_turns([
            MockTurn::tool_call("a", "unknown", json!({})),
            MockTurn::tool_call("b", "unknown", json!({})),
            MockTurn::text("never reached"),
        ]);
        let config = AgentConfig {
            max_iterations: 2,
            ..AgentConfig::default()
        };
        let mut agent = agent(&model, config);

        let (result, events) = send(&mut agent, "loop").await;

        assert!(matches!(result, Err(AgentError::IterationLimit(2))));
        assert!(matches!(events.last(), Some(AgentEvent::Failed(_))));
        assert_eq!(model.request_count(), 2);
        assert!(agent.history().pending_tool_calls().is_empty());
    }

    #[tokio::test]
    async fn a_provider_error_fails_the_turn() {
        let model = MockCompletionModel::from_turns([MockTurn::error("overloaded")]);
        let mut agent = agent(&model, AgentConfig::default());

        let (result, events) = send(&mut agent, "hi").await;

        assert!(matches!(result, Err(AgentError::Provider(..))));
        assert!(matches!(events.last(), Some(AgentEvent::Failed(_))));
        assert!(matches!(
            agent.history().messages().last(),
            Some(KadeAgentMessage::Error { .. })
        ));
    }

    #[tokio::test]
    async fn cancelling_mid_turn_answers_the_calls_that_never_ran() {
        let model = MockCompletionModel::from_turns([MockTurn::from_contents([
            tool_call("a", "unknown", json!({})),
            tool_call("b", "unknown", json!({})),
        ])]);
        let mut agent = agent(&model, AgentConfig::default());
        let cancel = agent.cancel_handle();

        let result = agent
            .send("go".into(), None, |event| {
                if matches!(event, AgentEvent::ToolCallFinished { .. }) {
                    cancel.store(true, Ordering::Relaxed);
                }
            })
            .await;

        assert!(matches!(result, Err(AgentError::Cancelled)));
        assert!(agent.history().pending_tool_calls().is_empty());
        assert!(agent
            .history()
            .messages()
            .iter()
            .any(|message| matches!(message,
            KadeAgentMessage::ToolResult { call_id, output, .. }
                if call_id.0 == "b" && output.content.contains("cancelled"))));
    }

    #[tokio::test]
    async fn a_new_turn_clears_an_earlier_cancel() {
        let model = MockCompletionModel::text("hi");
        let mut agent = agent(&model, AgentConfig::default());
        agent.cancel();

        assert!(send(&mut agent, "hello").await.0.is_ok());
    }

    #[tokio::test]
    async fn sending_without_a_model_fails_and_records_nothing() {
        let model = MockCompletionModel::text("unused");
        let mut agent = agent(&model, AgentConfig::default());
        agent.model = None;

        let (result, _) = send(&mut agent, "hi").await;

        assert!(matches!(result, Err(AgentError::NoModel(_))));
        assert!(agent.history().messages().is_empty());
    }

    /// Parks one `execute_statement` call directly, as if the permission
    /// check had asked for approval, so these tests can script the model's
    /// reply from the first request on. The real path is covered by
    /// `a_write_call_waits_for_approval_when_writes_are_allowed`.
    fn park_call(agent: &mut KadeAgent) -> ToolCallId {
        let call = PendingCall {
            id: ToolCallId("a".into()),
            name: "execute_statement".into(),
            args: json!({ "sql": "DELETE FROM users" }),
        };
        agent.history.push(KadeAgentMessage::User {
            text: "go".into(),
            context: None,
        });
        agent.history.push(KadeAgentMessage::ToolCall {
            id: call.id.clone(),
            name: call.name.clone(),
            args: call.args.clone(),
        });
        agent.awaiting_approval.push(call);
        ToolCallId("a".into())
    }

    #[tokio::test]
    async fn clearing_sends_the_next_turn_without_earlier_context() {
        let model = MockCompletionModel::from_turns([
            MockTurn::text("First answer."),
            MockTurn::text("Second answer."),
        ]);
        let mut agent = agent(&model, AgentConfig::default());
        send(&mut agent, "first question").await.0.unwrap();

        agent.clear_conversation();
        assert!(agent.history().messages().is_empty());
        send(&mut agent, "second question").await.0.unwrap();

        let requests = model.requests();
        let second = format!("{:?}", requests[1].chat_history);
        assert!(second.contains("second question"));
        assert!(
            !second.contains("first question") && !second.contains("First answer."),
            "the cleared turn must not reach the model: {second}"
        );
        // Same shape as a first turn: nothing but the system prompt and
        // the new question.
        assert_eq!(
            requests[1].chat_history.len(),
            requests[0].chat_history.len()
        );
    }

    #[tokio::test]
    async fn clearing_drops_calls_waiting_for_approval() {
        let model = MockCompletionModel::text("Fresh start.");
        let mut agent = agent(&model, AgentConfig::default());
        park_call(&mut agent);

        agent.clear_conversation();

        assert_eq!(agent.awaiting_approval().count(), 0);
        let (result, _) = send(&mut agent, "next").await;
        assert!(result.is_ok(), "a cleared agent takes new messages");
    }

    #[tokio::test]
    async fn sending_is_blocked_while_a_call_awaits_approval() {
        let model = MockCompletionModel::text("unused");
        let mut agent = agent(&model, AgentConfig::default());
        park_call(&mut agent);

        let (result, _) = send(&mut agent, "next").await;

        assert!(matches!(result, Err(AgentError::AwaitingApproval)));
        assert_eq!(model.request_count(), 0);
    }

    #[tokio::test]
    async fn declining_a_call_records_it_and_resumes_the_turn() {
        let model = MockCompletionModel::text("Okay, I won't run it.");
        let mut agent = agent(&model, AgentConfig::default());
        let call_id = park_call(&mut agent);

        let mut events = Vec::new();
        let result = agent
            .resolve_approval(&call_id, false, |event| events.push(event))
            .await;

        assert!(result.is_ok());
        assert!(agent.awaiting_approval.is_empty());
        let requests = model.requests();
        let results = last_tool_results(&requests[0]);
        assert!(results[0].is_error);
        assert!(matches!(events.last(), Some(AgentEvent::TurnFinished)));
    }

    fn ask_before_write() -> AgentConfig {
        AgentConfig {
            permission_mode: PermissionMode::AskBeforeWrite,
            ..AgentConfig::default()
        }
    }

    fn offered_tools(request: &CompletionRequest) -> Vec<String> {
        request
            .tools
            .iter()
            .map(|tool| tool.name.to_string())
            .collect()
    }

    #[tokio::test]
    async fn read_only_mode_hides_the_write_tool_and_denies_it() {
        let model = MockCompletionModel::from_turns([
            MockTurn::tool_call(
                "a",
                "execute_statement",
                json!({ "sql": "DELETE FROM users" }),
            ),
            MockTurn::text("I can't run that."),
        ]);
        let mut agent = agent(&model, AgentConfig::default());

        let (result, events) = send(&mut agent, "delete all users").await;

        assert!(result.is_ok());
        let requests = model.requests();
        assert!(!offered_tools(&requests[0]).contains(&"execute_statement".to_string()));
        assert!(
            !events.iter().any(|event| matches!(
                event,
                AgentEvent::ToolCallStarted { .. } | AgentEvent::ApprovalRequired { .. }
            )),
            "a denied call must never start: {events:?}"
        );
        assert!(last_tool_results(&requests[1])[0].is_error);
    }

    #[tokio::test]
    async fn a_write_call_waits_for_approval_when_writes_are_allowed() {
        let model = MockCompletionModel::from_turns([MockTurn::tool_call(
            "a",
            "execute_statement",
            json!({ "sql": "DELETE FROM users WHERE id = 1" }),
        )]);
        let mut agent = agent(&model, ask_before_write());

        let (result, events) = send(&mut agent, "delete user 1").await;

        assert!(result.is_ok());
        let request = &model.requests()[0];
        assert!(offered_tools(request).contains(&"execute_statement".to_string()));
        assert!(request
            .system_instructions()
            .unwrap()
            .ends_with(ASK_BEFORE_WRITE_PROMPT));
        assert!(events.iter().any(|event| matches!(event,
            AgentEvent::ApprovalRequired { name, .. } if name == "execute_statement")));
        assert!(!events
            .iter()
            .any(|event| matches!(event, AgentEvent::ToolCallStarted { .. })));
        assert_eq!(agent.awaiting_approval().count(), 1);
        assert_eq!(
            model.request_count(),
            1,
            "the turn pauses until the user answers"
        );
    }

    #[tokio::test]
    async fn a_proposed_note_waits_for_approval_in_every_mode() {
        for mode in [
            PermissionMode::ReadOnly,
            PermissionMode::AskBeforeWrite,
            PermissionMode::AllowWrites,
        ] {
            let model = MockCompletionModel::from_turns([MockTurn::tool_call(
                "a",
                "propose_note",
                json!({ "table": "orders", "text": "amounts are in cents" }),
            )]);
            let mut agent = agent(
                &model,
                AgentConfig {
                    permission_mode: mode,
                    ..AgentConfig::default()
                },
            );

            let (result, events) = send(&mut agent, "remember that").await;

            assert!(result.is_ok());
            assert!(offered_tools(&model.requests()[0]).contains(&"propose_note".to_string()));
            assert!(events.iter().any(|event| matches!(event,
                AgentEvent::ApprovalRequired { name, .. } if name == "propose_note")));
            assert_eq!(agent.awaiting_approval().count(), 1, "{mode:?}");
        }
    }

    #[tokio::test]
    async fn allowed_writes_run_without_asking() {
        let model = MockCompletionModel::from_turns([
            MockTurn::tool_call(
                "a",
                "execute_statement",
                json!({ "sql": "DELETE FROM users" }),
            ),
            MockTurn::text("done"),
        ]);
        let mut agent = agent(
            &model,
            AgentConfig {
                permission_mode: PermissionMode::AllowWrites,
                ..AgentConfig::default()
            },
        );

        let (result, events) = send(&mut agent, "delete all users").await;

        assert!(result.is_ok());
        assert!(model.requests()[0]
            .system_instructions()
            .unwrap()
            .ends_with(ALLOW_WRITES_PROMPT));
        assert!(!events
            .iter()
            .any(|event| matches!(event, AgentEvent::ApprovalRequired { .. })));
        assert!(events.iter().any(|event| matches!(event,
            AgentEvent::ToolCallStarted { name, .. } if name == "execute_statement")));
        assert_eq!(agent.awaiting_approval().count(), 0);
    }

    #[tokio::test]
    async fn reads_still_run_without_asking_when_writes_are_allowed() {
        let model = MockCompletionModel::from_turns([
            MockTurn::tool_call("a", "select_query", json!({ "sql": "DROP TABLE users" })),
            MockTurn::text("done"),
        ]);
        let mut agent = agent(&model, ask_before_write());

        let (result, events) = send(&mut agent, "go").await;

        assert!(result.is_ok());
        assert!(!events
            .iter()
            .any(|event| matches!(event, AgentEvent::ApprovalRequired { .. })));
        assert!(last_tool_results(&model.requests()[1])[0].is_error);
    }

    #[tokio::test]
    async fn approving_a_call_runs_it_and_resumes_the_turn() {
        let model = MockCompletionModel::text("It failed to connect.");
        let mut agent = agent(&model, ask_before_write());
        let call_id = park_call(&mut agent);

        let mut events = Vec::new();
        let result = agent
            .resolve_approval(&call_id, true, |event| events.push(event))
            .await;

        assert!(result.is_ok());
        assert!(agent.awaiting_approval.is_empty());
        assert!(events.iter().any(|event| matches!(event,
            AgentEvent::ToolCallStarted { name, .. } if name == "execute_statement")));
        // The driver never connected, so the approved statement fails —
        // but it did run, and its result went back to the model.
        let requests = model.requests();
        assert!(last_tool_results(&requests[0])[0].is_error);
        assert!(matches!(events.last(), Some(AgentEvent::TurnFinished)));
    }

    #[tokio::test]
    async fn resolving_an_unknown_call_fails() {
        let model = MockCompletionModel::text("unused");
        let mut agent = agent(&model, AgentConfig::default());

        let result = agent
            .resolve_approval(&ToolCallId("missing".into()), true, |_| {})
            .await;

        assert!(matches!(result, Err(AgentError::UnknownApproval(_))));
    }

    #[test]
    fn setting_an_api_key_builds_the_model() {
        let model = MockCompletionModel::text("unused");
        let mut agent = agent(&model, AgentConfig::default());
        agent.model = None;

        agent.set_api_key("sk-test".into());

        assert!(agent.model.is_some());
    }

    #[test]
    fn switching_model_on_the_same_provider_keeps_the_key() {
        let model = MockCompletionModel::text("unused");
        let mut agent = agent(&model, AgentConfig::default());
        agent.set_api_key("sk-test".into());

        agent.set_model(ModelSelection {
            provider: KadeAgentProvider::Anthropic,
            model_id: "claude-opus-5-5".into(),
            wire: ModelWire::Anthropic,
        });

        assert_eq!(agent.selection().model_id, "claude-opus-5-5");
        assert_eq!(agent.api_key.as_deref(), Some("sk-test"));
        assert!(agent.model.is_some());
    }

    #[test]
    fn a_selection_takes_its_wire_from_the_live_list_then_the_catalog_then_the_default() {
        use crate::agent::models::FetchedModel;

        let go = KadeAgentProvider::OpenCodeGo;
        let live = [FetchedModel::new("minimax-m3", Some(ModelWire::OpenAiChat))];
        let lists = [ProviderModels::build(go, Some(&live))];

        let from_live = ModelSelection::resolve(&ModelRef::new(go, "minimax-m3"), &lists);
        assert_eq!(from_live.wire, ModelWire::OpenAiChat);
        let from_catalog = ModelSelection::resolve(&ModelRef::new(go, "qwen3.8-max"), &lists);
        assert_eq!(from_catalog.wire, ModelWire::Anthropic);
        let unknown = ModelSelection::resolve(&ModelRef::new(go, "brand-new"), &lists);
        assert_eq!(unknown.wire, ModelWire::OpenAiChat);
        let openai =
            ModelSelection::resolve(&ModelRef::new(KadeAgentProvider::OpenAi, "gpt-7-nova"), &[]);
        assert_eq!(openai.wire, ModelWire::OpenAiResponses);
    }

    #[test]
    fn the_same_id_resolves_per_provider() {
        let go = ModelSelection::resolve(
            &ModelRef::new(KadeAgentProvider::OpenCodeGo, "gpt-6-luna"),
            &[],
        );
        let openai =
            ModelSelection::resolve(&ModelRef::new(KadeAgentProvider::OpenAi, "gpt-6-luna"), &[]);
        assert_eq!(go.provider, KadeAgentProvider::OpenCodeGo);
        assert_eq!(openai.provider, KadeAgentProvider::OpenAi);
        assert_eq!(openai.wire, ModelWire::OpenAiResponses);
    }

    #[test]
    fn every_supported_catalog_provider_maps_to_a_provider() {
        for provider in PROVIDERS.iter().filter(|provider| provider.supported) {
            assert!(
                KadeAgentProvider::from_catalog_name(provider.name).is_some(),
                "{}",
                provider.name
            );
        }
        assert_eq!(KadeAgentProvider::from_catalog_name("Nope"), None);
    }

    #[test]
    fn the_default_config_is_read_only() {
        assert_eq!(
            AgentConfig::default().permission_mode,
            PermissionMode::ReadOnly
        );
    }

    #[test]
    fn catalog_model_ids_map_to_their_provider() {
        let selection = ModelSelection::for_model_id(crate::agent::providers::DEFAULT_MODEL_ID);
        assert_eq!(
            selection,
            Some(ModelSelection {
                provider: KadeAgentProvider::Anthropic,
                model_id: crate::agent::providers::DEFAULT_MODEL_ID.into(),
                wire: ModelWire::Anthropic,
            })
        );
    }

    #[test]
    fn opencode_go_models_carry_their_wire() {
        let chat = ModelSelection::for_model_id("kimi-k3").unwrap();
        assert_eq!(chat.provider, KadeAgentProvider::OpenCodeGo);
        assert_eq!(chat.wire, ModelWire::OpenAiChat);
        let messages = ModelSelection::for_model_id("minimax-m3").unwrap();
        assert_eq!(messages.provider, KadeAgentProvider::OpenCodeGo);
        assert_eq!(messages.wire, ModelWire::Anthropic);
    }

    #[test]
    fn every_catalog_model_builds_without_a_network_call() {
        for provider in PROVIDERS.iter().filter(|provider| provider.supported) {
            let kade_provider = KadeAgentProvider::from_catalog_name(provider.name).unwrap();
            for model in provider.models {
                let selection = ModelSelection::for_model_id(model.id).unwrap();
                let built = kade_provider.build_model(&selection, "sk-test".into(), "s");
                assert_eq!(built.id(), Some(model.id));
            }
        }
    }

    #[test]
    fn clearing_starts_a_new_provider_session() {
        let model = MockCompletionModel::text("unused");
        let mut agent = agent(&model, AgentConfig::default());
        agent.set_model(ModelSelection::for_model_id("kimi-k3").unwrap());
        agent.set_api_key("sk-opencode".into());
        let before = agent.session_id.clone();

        agent.clear_conversation();

        assert_ne!(agent.session_id, before);
        assert!(agent.model.is_some());
    }

    #[test]
    fn switching_provider_rebuilds_on_the_new_wire() {
        let model = MockCompletionModel::text("unused");
        let mut agent = agent(&model, AgentConfig::default());
        agent.set_api_key("sk-test".into());

        agent.set_model(ModelSelection::for_model_id("glm-5.3").unwrap());
        // The OpenCode Go key is looked up again, not carried over.
        assert_ne!(agent.api_key.as_deref(), Some("sk-test"));
        agent.set_api_key("sk-opencode".into());

        assert_eq!(agent.selection().provider, KadeAgentProvider::OpenCodeGo);
        let model = agent.model.as_ref().unwrap();
        assert_eq!(model.name(), "opencode-go");
        assert_eq!(model.id(), Some("glm-5.3"));
    }

    #[test]
    fn unknown_or_unsupported_model_ids_have_no_selection() {
        assert_eq!(ModelSelection::for_model_id("gpt-5"), None);
        assert_eq!(ModelSelection::for_model_id("OpenAI"), None);
        assert_eq!(ModelSelection::for_model_id(""), None);
    }

    #[test]
    fn api_keys_are_trimmed_and_checked() {
        assert_eq!(
            validate_api_key("  sk-ant-123\n"),
            Ok("sk-ant-123".to_string())
        );
        assert!(validate_api_key("").is_err());
        assert!(validate_api_key("   ").is_err());
        assert!(validate_api_key("sk-ant 123").is_err());
    }

    #[test]
    fn the_environment_wins_over_a_saved_key() {
        assert_eq!(
            ApiKeySource::resolve(Some("sk"), true),
            ApiKeySource::Environment
        );
        assert_eq!(
            ApiKeySource::resolve(Some("sk"), false),
            ApiKeySource::Environment
        );
        assert_eq!(
            ApiKeySource::resolve(Some(""), true),
            ApiKeySource::Keychain
        );
        assert_eq!(ApiKeySource::resolve(None, true), ApiKeySource::Keychain);
        assert_eq!(ApiKeySource::resolve(None, false), ApiKeySource::Missing);
    }

    // The only test that touches this provider's credential id, so it can't
    // race another test over the shared fake keychain.
    #[test]
    fn saved_keys_round_trip_through_the_keychain() {
        let provider = KadeAgentProvider::Anthropic;
        provider.save_api_key("sk-ant-test").unwrap();
        assert!(provider.has_stored_api_key());

        provider.delete_api_key().unwrap();
        assert!(!provider.has_stored_api_key());
    }

    #[test]
    fn a_changed_key_rebuilds_the_model() {
        let model = MockCompletionModel::text("unused");
        let mut agent = agent(&model, AgentConfig::default());

        assert!(agent.apply_api_key(Some("sk-one".into())));
        assert!(agent.model.is_some());
        assert!(!agent.apply_api_key(Some("sk-one".into())));

        assert!(agent.apply_api_key(None));
        assert!(agent.model.is_none());
    }

    #[test]
    fn setting_the_same_model_keeps_the_current_one() {
        let model = MockCompletionModel::text("unused");
        let mut agent = agent(&model, AgentConfig::default());
        let before = agent.model.as_ref().unwrap().name().to_string();

        agent.set_model(agent.selection().clone());

        assert_eq!(agent.model.as_ref().unwrap().name(), before);
    }

    #[test]
    fn the_missing_key_error_says_where_to_add_one() {
        let error = AgentError::NoModel(KadeAgentProvider::OpenCodeGo);
        assert_eq!(
            error.to_string(),
            "No OpenCode Go API key — add one in Settings → Providers → OpenCode Go."
        );
    }

    #[test]
    fn the_missing_key_notice_offers_to_open_settings() {
        let notice = AgentError::NoModel(KadeAgentProvider::Anthropic).notice();
        assert_eq!(notice.tier, NoticeTier::Alert);
        assert_eq!(
            notice.action,
            Some(NoticeAction::OpenProviderSettings(
                KadeAgentProvider::Anthropic
            ))
        );
    }

    #[test]
    fn notices_use_the_tier_for_how_the_turn_ended() {
        assert_eq!(
            AgentError::Cancelled.notice(),
            AgentNotice::soft("Cancelled.")
        );
        for error in [
            AgentError::IterationLimit(10),
            AgentError::Refused("content filter".into()),
            AgentError::AwaitingApproval,
            AgentError::UnknownApproval(ToolCallId("x".into())),
        ] {
            assert_eq!(error.notice().tier, NoticeTier::Notice, "{error}");
        }
        assert!(AgentError::IterationLimit(10)
            .notice()
            .message
            .starts_with("Stopped after 10 steps"));
        assert_eq!(
            AgentError::Refused("content filter".into())
                .notice()
                .message,
            "The model stopped here: content filter"
        );
    }

    #[test]
    fn provider_failures_are_sorted_by_status_and_code() {
        use rig::ErrorKind;
        let classify = classify_provider_failure;
        let response = ErrorKind::ProviderResponse;

        assert_eq!(
            classify(response, Some(401), None),
            ProviderFailure::InvalidKey
        );
        assert_eq!(
            classify(response, Some(403), None),
            ProviderFailure::InvalidKey
        );
        assert_eq!(
            classify(response, None, Some("authentication_error")),
            ProviderFailure::InvalidKey
        );
        assert_eq!(
            classify(response, Some(429), None),
            ProviderFailure::RateLimited
        );
        assert_eq!(
            classify(response, Some(400), Some("rate_limit_error")),
            ProviderFailure::RateLimited
        );
        assert_eq!(
            classify(response, Some(529), None),
            ProviderFailure::Overloaded
        );
        assert_eq!(
            classify(response, Some(200), Some("overloaded_error")),
            ProviderFailure::Overloaded
        );
        assert_eq!(
            classify(ErrorKind::Http, None, None),
            ProviderFailure::Network
        );
        assert_eq!(classify(response, Some(400), None), ProviderFailure::Other);
    }

    #[test]
    fn provider_errors_from_rig_get_friendly_notices() {
        use rig::http_client::{Error, HeaderMap, StatusCode};

        let rate_limited = rig::ProviderError::from(Error::InvalidStatusCodeWithDetails {
            status: StatusCode::TOO_MANY_REQUESTS,
            body: "{}".into(),
            headers: HeaderMap::new(),
        });
        assert_eq!(
            AgentError::Provider(KadeAgentProvider::OpenCodeGo, Box::new(rate_limited))
                .notice()
                .message,
            "Hit OpenCode Go's rate limit — wait a moment and try again."
        );

        let unauthorized = rig::ProviderError::from(Error::InvalidStatusCodeWithDetails {
            status: StatusCode::UNAUTHORIZED,
            body: "{}".into(),
            headers: HeaderMap::new(),
        });
        let notice =
            AgentError::Provider(KadeAgentProvider::Anthropic, Box::new(unauthorized)).notice();
        assert_eq!(
            notice.action,
            Some(NoticeAction::OpenProviderSettings(
                KadeAgentProvider::Anthropic
            ))
        );

        let other = rig::ProviderError::Provider("weird".into());
        assert_eq!(
            AgentError::Provider(KadeAgentProvider::Anthropic, Box::new(other))
                .notice()
                .tier,
            NoticeTier::Alert
        );
    }
}
