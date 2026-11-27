//! The agent loop, run against scripted models.

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use rig::message::{AssistantContent, Message, ToolName, UserContent};
use rig::test_utils::{MockCompletionModel, MockTurn};
use serde_json::json;

use super::config::{
    ALLOW_WRITES_PROMPT, ASK_BEFORE_WRITE_PROMPT, DEFAULT_SYSTEM_PROMPT, READ_ONLY_PROMPT,
};
use super::*;
use crate::agent::provider::{KadeAgentProvider, ModelWire};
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
    let Some(Message::User { content }) = request.chat_history.last().map(AsRef::as_ref) else {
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

    use crate::agent::provider::openai::fixtures::{text_reply, tool_call_reply};

    let http = SequencedHttpClient::new([
        MockHttpResponse::success(tool_call_reply("call_1", "read_schema", "{}")),
        MockHttpResponse::success(text_reply("There are no tables I can see.")),
    ]);
    let selection = ModelSelection::for_model_id("gpt-6-sol").unwrap();
    assert_eq!(selection.provider, KadeAgentProvider::OpenAi);
    let unused = MockCompletionModel::text("unused");
    let mut agent = agent(&unused, AgentConfig::default());
    agent.selection = selection;
    agent.model = Some(crate::agent::provider::openai::build_model_on(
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
        request.chat_history.last().map(AsRef::as_ref),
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
    let call = PendingCall::new(
        ToolCallId("a".into()),
        "execute_statement".into(),
        json!({ "sql": "DELETE FROM users" }),
    );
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
fn session_ids_are_unique_header_values() {
    let (a, b) = (new_session_id(), new_session_id());
    assert_ne!(a, b);
    assert!(rig::http_client::HeaderValue::from_str(&a).is_ok());
}

/// An answer with one `a2ui` block holding `module`.
fn answer_with_module(module: &serde_json::Value) -> String {
    format!("Here you go.\n```a2ui\n{module}\n```\n")
}

/// A module that reads a query it never declares.
fn broken_module() -> serde_json::Value {
    json!({"v": 1, "layout": [{"type": "metric", "label": "x", "query": "nope", "column": "c"}]})
}

/// A module that needs nothing from the database.
fn choices_module() -> serde_json::Value {
    json!({"v": 1, "layout": [{"type": "choices", "options": [{"label": "More"}]}]})
}

/// The text of the user turn a request ends with.
fn last_user_text(request: &CompletionRequest) -> String {
    let Some(Message::User { content }) = request.chat_history.last().map(AsRef::as_ref) else {
        panic!("expected the request to end with a user turn");
    };
    content
        .iter()
        .filter_map(|part| match part {
            UserContent::Text(text) => Some(text.text.clone()),
            _ => None,
        })
        .collect()
}

fn shown_answers(events: &[AgentEvent]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::AssistantText(text) => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn the_preamble_explains_modules() {
    let model = MockCompletionModel::text("hi");
    let mut agent = agent(&model, AgentConfig::default());
    send(&mut agent, "hello").await.0.unwrap();
    let requests = model.requests();
    let preamble = requests[0].system_instructions().unwrap();
    assert!(preamble.contains(crate::agent::a2ui::UI_PROMPT));
}

#[tokio::test]
async fn a_broken_module_is_sent_back_and_only_the_fix_is_shown() {
    let broken = answer_with_module(&broken_module());
    let fixed = answer_with_module(&choices_module());
    let model = MockCompletionModel::from_turns([
        MockTurn::text(broken.clone()),
        MockTurn::text(fixed.clone()),
    ]);
    let mut agent = agent(&model, AgentConfig::default());

    let (result, events) = send(&mut agent, "show me").await;

    assert!(result.is_ok());
    assert_eq!(shown_answers(&events), [fixed.as_str()]);
    assert_eq!(model.request_count(), 2);
    let feedback = last_user_text(&model.requests()[1]);
    assert!(
        feedback.contains("Module 1: A component reads query `nope`"),
        "{feedback}"
    );
    assert!(matches!(
        agent.history().messages(),
        [
            KadeAgentMessage::User { .. },
            KadeAgentMessage::AssistantText { text },
            KadeAgentMessage::UiFeedback { .. },
            KadeAgentMessage::AssistantText { .. },
        ] if *text == broken
    ));
}

#[tokio::test]
async fn module_retries_are_capped_and_the_last_answer_is_shown() {
    let broken = answer_with_module(&broken_module());
    let model = MockCompletionModel::from_turns([
        MockTurn::text(broken.clone()),
        MockTurn::text(broken.clone()),
        MockTurn::text(broken.clone()),
        MockTurn::text("never reached"),
    ]);
    let mut agent = agent(&model, AgentConfig::default());

    let (result, events) = send(&mut agent, "show me").await;

    assert!(result.is_ok());
    assert_eq!(model.request_count(), 3);
    assert_eq!(shown_answers(&events), [broken.as_str()]);
}

#[tokio::test]
async fn module_queries_that_write_are_refused_before_the_database() {
    let writes = json!({
        "v": 1,
        "queries": {"q": "DELETE FROM users"},
        "layout": [{"type": "table", "query": "q"}]
    });
    let model = MockCompletionModel::from_turns([
        MockTurn::text(answer_with_module(&writes)),
        MockTurn::text("ok"),
    ]);
    let mut agent = agent(&model, AgentConfig::default());

    send(&mut agent, "show me").await.0.unwrap();

    let feedback = last_user_text(&model.requests()[1]);
    assert!(
        feedback.contains("Query `q`: only a read-only SELECT"),
        "{feedback}"
    );
}

#[tokio::test]
async fn modules_alongside_tool_calls_are_not_checked() {
    let model = MockCompletionModel::from_turns([
        MockTurn::from_contents([
            AssistantContent::text(answer_with_module(&broken_module())),
            tool_call("a", "unknown", json!({})),
        ]),
        MockTurn::text("done"),
    ]);
    let mut agent = agent(&model, AgentConfig::default());

    send(&mut agent, "go").await.0.unwrap();

    assert!(!agent
        .history()
        .messages()
        .iter()
        .any(|message| matches!(message, KadeAgentMessage::UiFeedback { .. })));
}

#[tokio::test]
async fn a_module_with_nothing_to_run_sends_no_rows() {
    let answer = answer_with_module(&choices_module());
    let model = MockCompletionModel::text(answer.clone());
    let mut agent = agent(&model, AgentConfig::default());

    let (result, events) = send(&mut agent, "what next?").await;

    assert!(result.is_ok());
    assert!(
        matches!(&events[..], [AgentEvent::AssistantText(text), AgentEvent::TurnFinished] if *text == answer)
    );
}
