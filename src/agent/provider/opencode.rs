//! OpenCode Go: opencode.ai's subscription gateway to open coding models.
//! It serves some models over Chat Completions and others over Messages,
//! and asks every client to name itself (`User-Agent`) and send a stable
//! `x-opencode-session` id so the gateway can cache prompts per session.

use rig::driver::DynModel;
use rig::http_client::{
    DynHttpClient, HeaderMap, HeaderValue, HttpClientExt, HttpMiddleware, Method, Request, Uri,
};
use rig::operation::Completion;
use rig::providers::anthropic::{self, AnthropicConfig};
use rig::providers::openai::{self, OpenAIConfig};
use rig::wasm_compat::WasmBoxedFuture;

use super::catalog::curated_models;
use super::{KadeAgentProvider, ModelWire};
use crate::agent::models::{FetchError, FetchedModel};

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

/// Go's own model list: ids only, nothing about which API serves each.
const MODELS_URL: &str = "https://opencode.ai/inference/go/v1/models";

/// OpenCode's public model metadata. Its `opencode-go` entry names the SDK
/// package each Go model is called through, which is what says its wire.
const MODELS_DEV_URL: &str = "https://models.dev/api.json";
const MODELS_DEV_PROVIDER: &str = "opencode-go";

const USER_AGENT: &str = concat!("kade/", env!("CARGO_PKG_VERSION"));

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
/// header value (never the case for the agent's uuids) just goes without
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
        ModelWire::OpenAiChat => OpenAIConfig::with_key(&OPENAI_DIALECT, api_key)
            .connect(http)
            .chat(model_id)
            .erase(),
        ModelWire::OpenAiResponses => OpenAIConfig::with_key(&OPENAI_DIALECT, api_key)
            .connect(http)
            .responses(model_id)
            .erase(),
        ModelWire::Anthropic => AnthropicConfig::with_key(&MESSAGES_DIALECT, api_key)
            .connect(http)
            .completion(model_id)
            .erase(),
    }
}

/// Go's models with the wire each is called over. The ids come from Go's
/// own list (what this key can use); the wires from models.dev, or from the
/// catalog when models.dev can't be reached. A model whose wire is unknown,
/// or one Kade can't call (Google's API), is left out.
pub async fn list_models(
    api_key: String,
    http: DynHttpClient,
) -> Result<Vec<FetchedModel>, FetchError> {
    let listing = get_json(&http, MODELS_URL, Some(&api_key)).await?;
    let ids = listing_ids(&listing)?;
    let wires = match get_json(&http, MODELS_DEV_URL, None).await {
        Ok(metadata) => Some(metadata),
        Err(error) => {
            eprintln!("kade: couldn't read OpenCode Go model metadata from models.dev: {error}");
            None
        }
    };
    let curated = curated_models(KadeAgentProvider::OpenCodeGo);
    Ok(ids
        .into_iter()
        .filter_map(|id| {
            let wire = match &wires {
                Some(metadata) => models_dev_wire(metadata, &id)?,
                None => curated.iter().find(|model| model.id == id)?.wire,
            };
            Some(FetchedModel::new(id, Some(wire)))
        })
        .collect())
}

/// `GET uri` as JSON, with Kade's user agent and, when given, the key.
async fn get_json(
    http: &DynHttpClient,
    uri: &str,
    api_key: Option<&str>,
) -> Result<serde_json::Value, FetchError> {
    let mut request = Request::get(uri).header("user-agent", USER_AGENT);
    if let Some(key) = api_key {
        request = request.header("authorization", format!("Bearer {key}"));
    }
    let request = request
        .body(Vec::<u8>::new())
        .map_err(|error| FetchError::Http(error.to_string()))?;
    let response = http
        .send::<_, Vec<u8>>(request)
        .await
        .map_err(|error| FetchError::Http(error.to_string()))?;
    let status = response.status();
    if !status.is_success() {
        return Err(FetchError::Http(format!("{uri} answered {status}")));
    }
    let body = response
        .into_body()
        .await
        .map_err(|error| FetchError::Http(error.to_string()))?;
    serde_json::from_slice(&body).map_err(|error| FetchError::Parse(error.to_string()))
}

/// The ids in an OpenAI-style `{ "data": [{ "id": … }] }` listing.
fn listing_ids(listing: &serde_json::Value) -> Result<Vec<String>, FetchError> {
    let data = listing["data"]
        .as_array()
        .ok_or_else(|| FetchError::Parse("no `data` list".to_string()))?;
    Ok(data
        .iter()
        .filter_map(|model| model["id"].as_str().map(str::to_string))
        .collect())
}

/// The wire models.dev says `id` is called over on OpenCode Go: its SDK
/// package, or the provider's when the model doesn't override it. `None`
/// for a model models.dev doesn't list, or an SDK Kade can't speak.
fn models_dev_wire(metadata: &serde_json::Value, id: &str) -> Option<ModelWire> {
    let provider = &metadata[MODELS_DEV_PROVIDER];
    let model = provider["models"].get(id)?;
    let npm = model["provider"]["npm"]
        .as_str()
        .or_else(|| provider["npm"].as_str())?;
    match npm {
        "@ai-sdk/anthropic" => Some(ModelWire::Anthropic),
        "@ai-sdk/openai" => Some(ModelWire::OpenAiResponses),
        "@ai-sdk/openai-compatible" => Some(ModelWire::OpenAiChat),
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use rig::completion::CompletionRequest;
    use rig::test_utils::{MockHttpResponse, RecordingHttpClient, SequencedHttpClient};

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

    #[tokio::test]
    async fn responses_models_go_to_the_responses_endpoint() {
        let (uri, _) = sent_request(ModelWire::OpenAiResponses, "gpt-6-luna").await;
        assert_eq!(uri, "https://opencode.ai/inference/go/openai/v1/responses");
    }

    fn go_listing(ids: &[&str]) -> String {
        let data: Vec<_> = ids
            .iter()
            .map(|id| serde_json::json!({ "id": id, "object": "model", "created": 1, "owned_by": "opencode" }))
            .collect();
        serde_json::json!({ "object": "list", "data": data }).to_string()
    }

    fn models_dev() -> String {
        serde_json::json!({
            "opencode": { "npm": "@ai-sdk/openai-compatible", "models": {} },
            "opencode-go": {
                "npm": "@ai-sdk/openai-compatible",
                "models": {
                    "kimi-k3": { "provider": { "api": "https://opencode.ai/inference/go/openai/v1" } },
                    "qwen3.8-max": { "provider": { "npm": "@ai-sdk/anthropic" } },
                    "gpt-6-luna": { "provider": { "npm": "@ai-sdk/openai" } },
                    "gemini-4-argon-contributor": { "provider": { "npm": "@ai-sdk/google" } }
                }
            }
        })
        .to_string()
    }

    #[tokio::test]
    async fn go_models_get_their_wire_from_models_dev() {
        let http = SequencedHttpClient::new([
            MockHttpResponse::success(go_listing(&[
                "kimi-k3",
                "qwen3.8-max",
                "gpt-6-luna",
                "gemini-4-argon-contributor",
                "brand-new",
            ])),
            MockHttpResponse::success(models_dev()),
        ]);

        let models = list_models("sk-go".into(), DynHttpClient::new(http.clone()))
            .await
            .unwrap();

        assert_eq!(
            models,
            [
                FetchedModel::new("kimi-k3", Some(ModelWire::OpenAiChat)),
                FetchedModel::new("qwen3.8-max", Some(ModelWire::Anthropic)),
                FetchedModel::new("gpt-6-luna", Some(ModelWire::OpenAiResponses)),
            ],
            "Gemini (Google's API) and models models.dev doesn't know are left out"
        );
        let requests = http.requests();
        assert_eq!(requests[0].uri, MODELS_URL);
        assert_eq!(requests[0].headers["authorization"], "Bearer sk-go");
        assert!(requests[0].headers["user-agent"]
            .to_str()
            .unwrap()
            .starts_with("kade/"));
        assert_eq!(requests[1].uri, MODELS_DEV_URL);
        assert!(
            !requests[1].headers.contains_key("authorization"),
            "the Go key must never go to models.dev"
        );
    }

    #[tokio::test]
    async fn without_models_dev_only_catalogued_go_models_are_kept() {
        let http = SequencedHttpClient::new([
            MockHttpResponse::success(go_listing(&["minimax-m3", "brand-new"])),
            MockHttpResponse::error(rig::http_client::StatusCode::BAD_GATEWAY, "down"),
        ]);

        let models = list_models("sk-go".into(), DynHttpClient::new(http))
            .await
            .unwrap();

        assert_eq!(
            models,
            [FetchedModel::new("minimax-m3", Some(ModelWire::Anthropic))]
        );
    }

    #[tokio::test]
    async fn a_rejected_go_listing_is_an_error() {
        let http = SequencedHttpClient::new([MockHttpResponse::error(
            rig::http_client::StatusCode::UNAUTHORIZED,
            "bad key",
        )]);
        assert!(list_models("sk-go".into(), DynHttpClient::new(http))
            .await
            .is_err());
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
    fn listing_ids_reads_the_data_list() {
        let listing =
            serde_json::json!({ "data": [{ "id": "a" }, { "name": "no id" }, { "id": "b" }] });
        assert_eq!(listing_ids(&listing).unwrap(), ["a", "b"]);
    }

    #[test]
    fn a_listing_without_data_is_a_parse_error() {
        assert!(matches!(
            listing_ids(&serde_json::json!({ "models": [] })),
            Err(FetchError::Parse(_))
        ));
        assert!(matches!(
            listing_ids(&serde_json::json!({ "data": "nope" })),
            Err(FetchError::Parse(_))
        ));
    }

    #[test]
    fn models_dev_wires_fall_back_to_the_providers_sdk() {
        let metadata = serde_json::json!({
            "opencode-go": {
                "npm": "@ai-sdk/openai-compatible",
                "models": {
                    "plain": {},
                    "messages": { "provider": { "npm": "@ai-sdk/anthropic" } },
                    "responses": { "provider": { "npm": "@ai-sdk/openai" } },
                    "google": { "provider": { "npm": "@ai-sdk/google" } }
                }
            }
        });
        assert_eq!(
            models_dev_wire(&metadata, "plain"),
            Some(ModelWire::OpenAiChat)
        );
        assert_eq!(
            models_dev_wire(&metadata, "messages"),
            Some(ModelWire::Anthropic)
        );
        assert_eq!(
            models_dev_wire(&metadata, "responses"),
            Some(ModelWire::OpenAiResponses)
        );
        assert_eq!(models_dev_wire(&metadata, "google"), None);
        assert_eq!(models_dev_wire(&metadata, "unlisted"), None);
    }

    #[test]
    fn models_dev_without_any_sdk_gives_no_wire() {
        let metadata = serde_json::json!({ "opencode-go": { "models": { "m": {} } } });
        assert_eq!(models_dev_wire(&metadata, "m"), None);
    }
}
