//! Each provider's model list, fetched live and merged with the curated
//! catalog in `providers.rs` (#206). The catalog is the fallback when there's
//! no key or the fetch fails, and the source of descriptions; the live list
//! decides which models are actually offered.
//!
//! Adding a provider means one arm in [`fetch_models`] and its own listing
//! function; merging, filtering and caching are shared.

use rig::http_client::DynHttpClient;
use rig::providers::anthropic::AnthropicConfig;

use crate::agent::core::KadeAgentProvider;
use crate::agent::providers::{curated_models, CatalogModel, ModelWire};
use crate::agent::{openai, opencode};

/// One model a provider says it serves. `wire` is `None` when the listing
/// doesn't say how to call it; the catalog or the provider's default fills
/// that in.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FetchedModel {
    pub id: String,
    pub wire: Option<ModelWire>,
}

impl FetchedModel {
    pub fn new(id: impl Into<String>, wire: Option<ModelWire>) -> Self {
        Self {
            id: id.into(),
            wire,
        }
    }
}

/// A model the picker can offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelEntry {
    pub id: String,
    /// Only curated models have one.
    pub description: Option<String>,
    pub wire: ModelWire,
}

/// A model of one provider. Ids alone collide: `gpt-6-luna` is served by
/// both OpenAI and OpenCode Go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelRef {
    pub provider: KadeAgentProvider,
    pub id: String,
}

impl ModelRef {
    pub fn new(provider: KadeAgentProvider, id: impl Into<String>) -> Self {
        Self {
            provider,
            id: id.into(),
        }
    }
}

/// Where a provider's current list came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListSource {
    /// Only the curated catalog: no key, or no successful fetch yet.
    Catalog,
    /// A fetched list, possibly from the on-disk cache.
    Live,
}

/// One provider's list as the picker shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderModels {
    pub provider: KadeAgentProvider,
    pub models: Vec<ModelEntry>,
    pub source: ListSource,
    /// A fetch for this provider is in flight.
    pub refreshing: bool,
}

impl ProviderModels {
    /// The list from the catalog alone, or merged with `live` when there is
    /// one.
    pub fn build(provider: KadeAgentProvider, live: Option<&[FetchedModel]>) -> Self {
        Self {
            provider,
            models: merge(curated_models(provider), live),
            source: if live.is_some() {
                ListSource::Live
            } else {
                ListSource::Catalog
            },
            refreshing: false,
        }
    }

    pub fn find(&self, id: &str) -> Option<&ModelEntry> {
        self.models.iter().find(|model| model.id == id)
    }
}

/// Every supported provider's catalog-only list.
#[cfg(test)]
pub fn catalog_lists() -> Vec<ProviderModels> {
    KadeAgentProvider::ALL
        .into_iter()
        .map(|provider| ProviderModels::build(provider, None))
        .collect()
}

/// Curated models still in `live` come first, in catalog order and with
/// their descriptions; then every other live model, sorted by id. Without a
/// live list the catalog is returned as-is.
pub fn merge(curated: &[CatalogModel], live: Option<&[FetchedModel]>) -> Vec<ModelEntry> {
    let Some(live) = live else {
        return curated
            .iter()
            .map(|model| ModelEntry {
                id: model.id.to_string(),
                description: Some(model.description.to_string()),
                wire: model.wire,
            })
            .collect();
    };

    let mut entries: Vec<_> = curated
        .iter()
        .filter_map(|model| {
            let fetched = live.iter().find(|fetched| fetched.id == model.id)?;
            Some(ModelEntry {
                id: model.id.to_string(),
                description: Some(model.description.to_string()),
                wire: fetched.wire.unwrap_or(model.wire),
            })
        })
        .collect();

    let mut rest: Vec<_> = live
        .iter()
        .filter(|fetched| !curated.iter().any(|model| model.id == fetched.id))
        .filter_map(|fetched| {
            Some(ModelEntry {
                id: fetched.id.clone(),
                description: None,
                wire: fetched.wire?,
            })
        })
        .collect();
    rest.sort_by(|a, b| a.id.cmp(&b.id));
    rest.dedup_by(|a, b| a.id == b.id);
    entries.extend(rest);
    entries
}

/// One provider's models matching the picker's query.
#[derive(Debug, PartialEq, Eq)]
pub struct ProviderMatches<'a> {
    pub list: &'a ProviderModels,
    pub models: Vec<&'a ModelEntry>,
}

/// Providers (and their models) matching `query`, case-insensitively: a
/// provider whose name matches keeps all its models, otherwise only models
/// whose id matches are kept. An empty query matches everything.
pub fn filter_providers<'a>(lists: &'a [ProviderModels], query: &str) -> Vec<ProviderMatches<'a>> {
    let query = query.trim().to_lowercase();
    lists
        .iter()
        .filter_map(|list| {
            let name_matches = list.provider.display_name().to_lowercase().contains(&query);
            let models: Vec<_> = list
                .models
                .iter()
                .filter(|model| name_matches || model.id.to_lowercase().contains(&query))
                .collect();
            (name_matches || !models.is_empty()).then_some(ProviderMatches { list, models })
        })
        .collect()
}

/// The models keyboard navigation moves through, in display order — only
/// those of providers that are `ready` (have an API key).
pub fn selectable_models(
    matches: &[ProviderMatches],
    ready: impl Fn(KadeAgentProvider) -> bool,
) -> Vec<ModelRef> {
    matches
        .iter()
        .filter(|group| ready(group.list.provider))
        .flat_map(|group| {
            group
                .models
                .iter()
                .map(|model| ModelRef::new(group.list.provider, model.id.clone()))
        })
        .collect()
}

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
    let models = match provider {
        KadeAgentProvider::Anthropic => anthropic_models(api_key, http).await?,
        KadeAgentProvider::OpenAi => openai::list_models(api_key, http).await?,
        KadeAgentProvider::OpenCodeGo => opencode::list_models(api_key, http).await?,
    };
    Ok(models
        .into_iter()
        .filter(|model| is_agent_chat_model(provider, &model.id))
        .map(|model| FetchedModel {
            wire: Some(model.wire.unwrap_or_else(|| provider.default_wire())),
            ..model
        })
        .collect())
}

/// Anthropic lists only its Claude models, all over Messages.
async fn anthropic_models(
    api_key: String,
    http: DynHttpClient,
) -> Result<Vec<FetchedModel>, FetchError> {
    let list = AnthropicConfig::new(api_key)
        .connect(http)
        .list_models()
        .await
        .map_err(|error| FetchError::Http(error.to_string()))?;
    Ok(list
        .into_iter()
        .map(|model| FetchedModel::new(model.id, Some(ModelWire::Anthropic)))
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

    fn fetched(ids: &[&str]) -> Vec<FetchedModel> {
        ids.iter()
            .map(|id| FetchedModel::new(*id, Some(ModelWire::OpenAiResponses)))
            .collect()
    }

    fn ids(entries: &[ModelEntry]) -> Vec<&str> {
        entries.iter().map(|entry| entry.id.as_str()).collect()
    }

    #[test]
    fn an_empty_query_lists_every_provider_in_order() {
        let lists = catalog_lists();
        let matches = filter_providers(&lists, "");
        assert_eq!(matches.len(), KadeAgentProvider::ALL.len());
        let models = selectable_models(&matches, |_| true);
        assert_eq!(
            models[..3],
            [
                ModelRef::new(KadeAgentProvider::Anthropic, "claude-sonnet-4-5"),
                ModelRef::new(KadeAgentProvider::Anthropic, "claude-opus-4-5"),
                ModelRef::new(KadeAgentProvider::Anthropic, "claude-haiku-4-5"),
            ]
        );
    }

    #[test]
    fn a_provider_name_query_keeps_all_its_models() {
        let lists = catalog_lists();
        let matches = filter_providers(&lists, "opencode");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].models.len(), matches[0].list.models.len());
    }

    #[test]
    fn a_query_filters_by_model_id_case_insensitively() {
        let lists = catalog_lists();
        let matches = filter_providers(&lists, "OPUS");
        assert_eq!(
            selectable_models(&matches, |_| true),
            [ModelRef::new(
                KadeAgentProvider::Anthropic,
                "claude-opus-4-5"
            )]
        );
        assert!(filter_providers(&lists, "zzz").is_empty());
    }

    #[test]
    fn providers_that_arent_ready_are_skipped() {
        let lists = catalog_lists();
        let matches = filter_providers(&lists, "");
        let models = selectable_models(&matches, |provider| {
            provider == KadeAgentProvider::OpenCodeGo
        });
        assert!(models
            .iter()
            .all(|model| model.provider == KadeAgentProvider::OpenCodeGo));
        assert!(!models.is_empty());
    }

    #[test]
    fn the_same_id_on_two_providers_is_two_choices() {
        let live = [FetchedModel::new(
            "gpt-6-luna",
            Some(ModelWire::OpenAiResponses),
        )];
        let lists = [
            ProviderModels::build(KadeAgentProvider::OpenCodeGo, Some(&live)),
            ProviderModels::build(KadeAgentProvider::OpenAi, Some(&live)),
        ];
        let models = selectable_models(&filter_providers(&lists, "luna"), |_| true);
        assert_eq!(
            models,
            [
                ModelRef::new(KadeAgentProvider::OpenCodeGo, "gpt-6-luna"),
                ModelRef::new(KadeAgentProvider::OpenAi, "gpt-6-luna"),
            ]
        );
    }

    #[test]
    fn without_a_live_list_the_catalog_is_used() {
        let entries = merge(curated_models(KadeAgentProvider::OpenAi), None);
        assert_eq!(ids(&entries), ["gpt-6.1-sol", "gpt-6-sol", "gpt-6-luna"]);
        assert!(entries.iter().all(|entry| entry.description.is_some()));
    }

    #[test]
    fn curated_models_come_first_then_the_rest_alphabetically() {
        let live = fetched(&["gpt-7-nova", "gpt-6-luna", "gpt-6.1-sol", "gpt-5.4-mini"]);
        let entries = merge(curated_models(KadeAgentProvider::OpenAi), Some(&live));
        assert_eq!(
            ids(&entries),
            ["gpt-6.1-sol", "gpt-6-luna", "gpt-5.4-mini", "gpt-7-nova"]
        );
        assert!(entries[0].description.is_some());
        assert_eq!(entries[2].description, None);
    }

    #[test]
    fn a_curated_model_the_provider_no_longer_lists_is_dropped() {
        let live = fetched(&["gpt-6-sol"]);
        let entries = merge(curated_models(KadeAgentProvider::OpenAi), Some(&live));
        assert_eq!(ids(&entries), ["gpt-6-sol"]);
    }

    #[test]
    fn the_live_wire_wins_and_unknown_wires_are_dropped() {
        let live = vec![
            FetchedModel::new("minimax-m3", Some(ModelWire::OpenAiChat)),
            FetchedModel::new("mystery", None),
        ];
        let entries = merge(curated_models(KadeAgentProvider::OpenCodeGo), Some(&live));
        assert_eq!(ids(&entries), ["minimax-m3"]);
        assert_eq!(entries[0].wire, ModelWire::OpenAiChat);
    }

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
}
