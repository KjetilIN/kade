//! Fetching a provider's live model list, keeping only the models the
//! agent can chat with.

use rig::http_client::DynHttpClient;

use super::FetchedModel;
use crate::agent::provider::KadeAgentProvider;

#[derive(Debug)]
pub enum FetchError {
    Http(String),
    /// The reply didn't have the expected shape.
    Parse(String),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(message) => write!(f, "request failed: {message}"),
            Self::Parse(message) => write!(f, "unexpected reply: {message}"),
        }
    }
}

/// Fetches `provider`'s chat models over `http`. Every returned model has a
/// wire: a listing that doesn't say one gets the provider's default.
pub async fn fetch_models(
    provider: KadeAgentProvider,
    api_key: String,
    http: DynHttpClient,
) -> Result<Vec<FetchedModel>, FetchError> {
    let models = provider.list_models(api_key, http).await?;
    Ok(models
        .into_iter()
        .filter(|model| is_agent_chat_model(provider, &model.id))
        .map(|model| FetchedModel {
            wire: Some(model.wire.unwrap_or_else(|| provider.default_wire())),
            ..model
        })
        .collect())
}

/// Parts of OpenAI model ids that mark a model the agent can't chat with.
const OPENAI_NON_CHAT: &[&str] = &[
    "embedding",
    "tts",
    "whisper",
    "dall-e",
    "image",
    "audio",
    "realtime",
    "transcribe",
    "moderation",
    "search",
];

/// Whether the agent can hold a tool-using conversation with this model.
/// Listings include embedding, speech and image models too.
fn is_agent_chat_model(provider: KadeAgentProvider, id: &str) -> bool {
    match provider {
        KadeAgentProvider::Anthropic => id.starts_with("claude-"),
        KadeAgentProvider::OpenAi => {
            (id.starts_with("gpt-") || id.starts_with('o'))
                && !OPENAI_NON_CHAT.iter().any(|part| id.contains(part))
        }
        // OpenCode Go only lists coding models; ones Kade can't call are
        // already dropped by its listing.
        KadeAgentProvider::OpenCodeGo => true,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use rig::test_utils::RecordingHttpClient;

    use super::*;
    use crate::agent::provider::ModelWire;

    #[test]
    fn openai_listings_keep_only_chat_models() {
        for id in ["gpt-6-sol", "gpt-5.4-mini", "o4-mini"] {
            assert!(is_agent_chat_model(KadeAgentProvider::OpenAi, id), "{id}");
        }
        for id in [
            "text-embedding-3-large",
            "gpt-4o-mini-tts",
            "whisper-1",
            "dall-e-3",
            "gpt-image-1",
            "gpt-4o-realtime-preview",
            "gpt-4o-transcribe",
            "omni-moderation-latest",
            "gpt-4o-search-preview",
            "gpt-4o-audio-preview",
            "babbage-002",
        ] {
            assert!(!is_agent_chat_model(KadeAgentProvider::OpenAi, id), "{id}");
        }
    }

    #[tokio::test]
    async fn anthropic_lists_its_models_endpoint_with_the_key() {
        let recorder = RecordingHttpClient::new(
            serde_json::json!({
                "data": [
                    { "type": "model", "id": "claude-sonnet-5-5", "display_name": "Claude Sonnet 5.5", "created_at": "2026-09-01T00:00:00Z" },
                    { "type": "model", "id": "claude-opus-5-5", "display_name": "Claude Opus 5.5", "created_at": "2026-09-01T00:00:00Z" }
                ],
                "has_more": false,
                "first_id": "claude-sonnet-5-5",
                "last_id": "claude-opus-5-5"
            })
            .to_string(),
        );

        let models = fetch_models(
            KadeAgentProvider::Anthropic,
            "sk-ant-test".into(),
            DynHttpClient::new(recorder.clone()),
        )
        .await
        .unwrap();

        assert_eq!(
            models,
            [
                FetchedModel::new("claude-sonnet-5-5", Some(ModelWire::Anthropic)),
                FetchedModel::new("claude-opus-5-5", Some(ModelWire::Anthropic)),
            ]
        );
        let request = recorder.requests().into_iter().next().unwrap();
        assert!(
            request
                .uri
                .starts_with("https://api.anthropic.com/v1/models"),
            "{}",
            request.uri
        );
        assert_eq!(request.headers["x-api-key"], "sk-ant-test");
    }

    #[tokio::test]
    async fn a_failed_listing_is_an_error() {
        let recorder =
            RecordingHttpClient::with_error(rig::http_client::StatusCode::UNAUTHORIZED, "bad key");
        let result = fetch_models(
            KadeAgentProvider::Anthropic,
            "sk-ant-test".into(),
            DynHttpClient::new(recorder),
        )
        .await;
        assert!(result.is_err());
    }

    #[test]
    fn anthropic_listings_keep_only_claude_models() {
        assert!(is_agent_chat_model(
            KadeAgentProvider::Anthropic,
            "claude-sonnet-5-5"
        ));
        assert!(!is_agent_chat_model(
            KadeAgentProvider::Anthropic,
            "anthropic-embed"
        ));
    }

    #[test]
    fn opencode_go_listings_are_kept_as_is() {
        assert!(is_agent_chat_model(
            KadeAgentProvider::OpenCodeGo,
            "anything"
        ));
    }

    #[test]
    fn fetch_errors_say_what_failed() {
        assert_eq!(
            FetchError::Http("timeout".into()).to_string(),
            "request failed: timeout"
        );
        assert_eq!(
            FetchError::Parse("no data".into()).to_string(),
            "unexpected reply: no data"
        );
    }
}
