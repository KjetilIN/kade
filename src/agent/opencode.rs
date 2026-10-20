//! OpenCode Go: opencode.ai's subscription gateway to open coding models.
//! It serves some models over Chat Completions and others over Messages,
//! and asks every client to name itself (`User-Agent`) and send a stable
//! `x-opencode-session` id so the gateway can cache prompts per session.

use rig::driver::DynModel;
use rig::http_client::{DynHttpClient, HeaderMap, HeaderValue, HttpMiddleware, Method, Uri};
use rig::operation::Completion;
use rig::providers::anthropic::{self, AnthropicConfig};
use rig::providers::openai::{self, OpenAIConfig};
use rig::wasm_compat::WasmBoxedFuture;

use crate::agent::providers::ModelWire;

/// The Chat Completions root (`/chat/completions` is appended).
const OPENAI_DIALECT: openai::wire::Dialect = openai::wire::Dialect::gateway(
    "opencode-go",
    "https://opencode.ai/inference/go/openai/v1",
    "OPENCODE_API_KEY",
);

/// The Messages root (`/v1/messages` is appended).
const MESSAGES_DIALECT: anthropic::Dialect = anthropic::compatible(
    "opencode-go",
    "https://opencode.ai/inference/go/anthropic",
    "OPENCODE_API_KEY",
    None,
);

pub const SESSION_HEADER: &str = "x-opencode-session";

const USER_AGENT: &str = concat!("kade/", env!("CARGO_PKG_VERSION"));

/// A fresh id for one conversation; a cleared conversation gets a new one.
pub fn new_session_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Adds Kade's user agent and the conversation's session id to every
/// request.
struct SessionHeaders {
    session: HeaderValue,
}

impl SessionHeaders {
    fn apply(&self, headers: &mut HeaderMap) {
        headers.insert("user-agent", HeaderValue::from_static(USER_AGENT));
        headers.insert(SESSION_HEADER, self.session.clone());
    }
}

impl HttpMiddleware for SessionHeaders {
    fn before_request_headers<'a>(
        &'a self,
        _method: &'a Method,
        _uri: &'a Uri,
        headers: &'a mut HeaderMap,
    ) -> WasmBoxedFuture<'a, rig::http_client::Result<()>> {
        self.apply(headers);
        Box::pin(async { Ok(()) })
    }
}

/// `http` with the session headers attached. An id that isn't a valid
/// header value (never the case for `new_session_id`) just goes without
/// the session header.
fn with_session_headers(http: DynHttpClient, session_id: &str) -> DynHttpClient {
    match HeaderValue::from_str(session_id) {
        Ok(session) => http.with_middleware(SessionHeaders { session }),
        Err(_) => http,
    }
}

/// `model_id` over `wire`, on the shared reqwest transport.
pub fn build_model(
    wire: ModelWire,
    model_id: &str,
    api_key: String,
    session_id: &str,
) -> DynModel<Completion> {
    let http = with_session_headers(rig_reqwest::shared(), session_id);
    build_model_on(http, wire, model_id, api_key)
}

fn build_model_on(
    http: DynHttpClient,
    wire: ModelWire,
    model_id: &str,
    api_key: String,
) -> DynModel<Completion> {
    match wire {
        // The gateway has no Responses endpoint, and no OpenCode Go model is
        // catalogued on it; Chat Completions is its OpenAI-shaped route.
        ModelWire::OpenAiChat | ModelWire::OpenAiResponses => {
            OpenAIConfig::with_key(&OPENAI_DIALECT, api_key)
                .connect(http)
                .chat(model_id)
                .erase()
        }
        ModelWire::Anthropic => AnthropicConfig::with_key(&MESSAGES_DIALECT, api_key)
            .connect(http)
            .completion(model_id)
            .erase(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use rig::completion::CompletionRequest;
    use rig::test_utils::RecordingHttpClient;

    use super::*;

    /// Sends one request for `model_id` over `wire` and returns where it
    /// went and with which session header. The canned reply doesn't parse,
    /// which doesn't matter: only the request is checked.
    async fn sent_request(wire: ModelWire, model_id: &str) -> (String, HeaderMap) {
        let recorder = RecordingHttpClient::new("{}");
        let http = with_session_headers(DynHttpClient::new(recorder.clone()), "session-1");
        let model = build_model_on(http, wire, model_id, "sk-test".into());
        let _ = model.call(CompletionRequest::new("hi")).await;
        let request = recorder.requests().into_iter().next().unwrap();
        (request.uri, request.headers)
    }

    #[tokio::test]
    async fn chat_models_go_to_the_chat_completions_endpoint_with_the_session() {
        let (uri, headers) = sent_request(ModelWire::OpenAiChat, "kimi-k3").await;
        assert_eq!(
            uri,
            "https://opencode.ai/inference/go/openai/v1/chat/completions"
        );
        assert_eq!(headers[SESSION_HEADER], "session-1");
        assert_eq!(headers["authorization"], "Bearer sk-test");
    }

    #[tokio::test]
    async fn messages_models_go_to_the_messages_endpoint_with_the_session() {
        let (uri, headers) = sent_request(ModelWire::Anthropic, "minimax-m3").await;
        assert_eq!(
            uri,
            "https://opencode.ai/inference/go/anthropic/v1/messages"
        );
        assert_eq!(headers[SESSION_HEADER], "session-1");
    }

    #[test]
    fn every_request_names_kade_and_the_session() {
        let middleware = SessionHeaders {
            session: HeaderValue::from_static("session-1"),
        };
        let mut headers = HeaderMap::new();
        middleware.apply(&mut headers);
        assert_eq!(headers[SESSION_HEADER], "session-1");
        assert!(headers["user-agent"]
            .to_str()
            .is_ok_and(|agent| agent.starts_with("kade/")));
    }

    #[test]
    fn session_ids_are_unique_header_values() {
        let (a, b) = (new_session_id(), new_session_id());
        assert_ne!(a, b);
        assert!(HeaderValue::from_str(&a).is_ok());
    }
}
