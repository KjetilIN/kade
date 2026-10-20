//! Provider/model catalog the model picker renders against. A provider
//! Kade doesn't `support` yet is listed but none of its models can ever be
//! selected; a supported one's models are only offered once it has an API
//! key (the picker decides that, see `selectable_ids`). Each model records which wire format its provider serves it
//! over, since OpenCode Go mixes OpenAI- and Anthropic-shaped endpoints and
//! OpenAI's own models go over its Responses API.

/// The API shape a model is called through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelWire {
    /// Anthropic's Messages API (`/v1/messages`).
    Anthropic,
    /// OpenAI's Chat Completions API (`/chat/completions`).
    OpenAiChat,
    /// OpenAI's Responses API (`/responses`). OpenAI's reasoning models only
    /// take tools over this one.
    OpenAiResponses,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CatalogModel {
    pub id: &'static str,
    pub description: &'static str,
    pub wire: ModelWire,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CatalogProvider {
    pub name: &'static str,
    /// Whether Kade can talk to this provider yet.
    pub supported: bool,
    pub models: &'static [CatalogModel],
}

pub const DEFAULT_MODEL_ID: &str = "claude-sonnet-4-5";

const fn chat(id: &'static str, description: &'static str) -> CatalogModel {
    CatalogModel {
        id,
        description,
        wire: ModelWire::OpenAiChat,
    }
}

const fn responses(id: &'static str, description: &'static str) -> CatalogModel {
    CatalogModel {
        id,
        description,
        wire: ModelWire::OpenAiResponses,
    }
}

const fn messages(id: &'static str, description: &'static str) -> CatalogModel {
    CatalogModel {
        id,
        description,
        wire: ModelWire::Anthropic,
    }
}

pub const PROVIDERS: &[CatalogProvider] = &[
    CatalogProvider {
        name: "Anthropic",
        supported: true,
        models: &[
            messages(
                "claude-sonnet-4-5",
                "Balanced — fast enough for most queries",
            ),
            messages(
                "claude-opus-4-5",
                "Most capable — slower, best for hard schemas",
            ),
            messages(
                "claude-haiku-4-5",
                "Fastest — simple lookups and quick questions",
            ),
        ],
    },
    CatalogProvider {
        name: "OpenCode Go",
        supported: true,
        models: &[
            chat("kimi-k3", "Moonshot's flagship — strong tool use"),
            chat("kimi-k2.7-code", "Kimi tuned for code"),
            chat("glm-5.3", "Zhipu's flagship — solid all-rounder"),
            chat("glm-5.3-flash", "Fast GLM for quick lookups"),
            chat("deepseek-v4-pro", "DeepSeek's most capable model"),
            chat("deepseek-v4.1-flash", "Fast, cheap DeepSeek"),
            chat("mimo-v2.6-pro", "Xiaomi's most capable model"),
            messages("minimax-m3", "MiniMax's flagship agent model"),
            messages("qwen3.8-max", "Alibaba's most capable Qwen"),
            messages("qwen3.8-flash", "Fast Qwen for simple questions"),
        ],
    },
    CatalogProvider {
        name: "OpenAI",
        supported: true,
        models: &[
            responses(
                "gpt-6.1-sol",
                "Most capable — slower, best for hard schemas",
            ),
            responses("gpt-6-sol", "Balanced — fast enough for most queries"),
            responses("gpt-6-luna", "Fastest — simple lookups and quick questions"),
        ],
    },
];

/// The catalog entry for a selectable model id.
pub fn find_model(id: &str) -> Option<(&'static CatalogProvider, &'static CatalogModel)> {
    PROVIDERS
        .iter()
        .filter(|provider| provider.supported)
        .find_map(|provider| {
            provider
                .models
                .iter()
                .find(|model| model.id == id)
                .map(|model| (provider, model))
        })
}

/// Whether `id` belongs to a supported provider — the only models that
/// may ever be selected (whether its key is set up is checked separately).
pub fn is_selectable(id: &str) -> bool {
    find_model(id).is_some()
}

#[derive(Debug, PartialEq, Eq)]
pub struct ProviderMatches {
    pub provider: &'static CatalogProvider,
    pub models: Vec<&'static CatalogModel>,
}

/// Providers (and their models) matching `query`, case-insensitively: a
/// provider whose name matches keeps all its models, otherwise only models
/// whose id matches are kept. An empty query matches everything.
pub fn filter_providers(query: &str) -> Vec<ProviderMatches> {
    let query = query.trim().to_lowercase();
    PROVIDERS
        .iter()
        .filter_map(|provider| {
            let name_matches = provider.name.to_lowercase().contains(&query);
            let models: Vec<_> = provider
                .models
                .iter()
                .filter(|model| name_matches || model.id.to_lowercase().contains(&query))
                .collect();
            (name_matches || !models.is_empty()).then_some(ProviderMatches { provider, models })
        })
        .collect()
}

/// The ids keyboard navigation moves through, in display order — only
/// models of providers that are `ready` (supported, with an API key).
pub fn selectable_ids(
    matches: &[ProviderMatches],
    ready: impl Fn(&CatalogProvider) -> bool,
) -> Vec<&'static str> {
    matches
        .iter()
        .filter(|group| ready(group.provider))
        .flat_map(|group| group.models.iter().map(|model| model.id))
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn default_model_is_selectable() {
        assert!(is_selectable(DEFAULT_MODEL_ID));
    }

    #[test]
    fn unknown_ids_are_not_selectable() {
        assert!(!is_selectable("gpt-5"));
        assert!(!is_selectable("OpenAI"));
        assert!(!is_selectable(""));
    }

    #[test]
    fn openai_models_are_selectable_over_responses() {
        for id in ["gpt-6.1-sol", "gpt-6-sol", "gpt-6-luna"] {
            let (provider, model) = find_model(id).unwrap();
            assert_eq!(provider.name, "OpenAI");
            assert_eq!(model.wire, ModelWire::OpenAiResponses);
        }
    }

    #[test]
    fn empty_query_lists_every_provider() {
        let matches = filter_providers("");
        assert_eq!(matches.len(), PROVIDERS.len());
        let ids = selectable_ids(&matches, |provider| provider.supported);
        assert_eq!(
            ids[..3],
            ["claude-sonnet-4-5", "claude-opus-4-5", "claude-haiku-4-5"]
        );
        assert!(ids.contains(&"kimi-k3"));
        assert!(ids.contains(&"minimax-m3"));
    }

    #[test]
    fn opencode_go_models_are_selectable_with_their_wire() {
        let (provider, model) = find_model("kimi-k3").unwrap();
        assert_eq!(provider.name, "OpenCode Go");
        assert_eq!(model.wire, ModelWire::OpenAiChat);
        let (_, model) = find_model("minimax-m3").unwrap();
        assert_eq!(model.wire, ModelWire::Anthropic);
    }

    #[test]
    fn provider_name_query_keeps_all_its_models() {
        let matches = filter_providers("opencode");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].models.len(), matches[0].provider.models.len());
    }

    #[test]
    fn model_ids_are_unique_across_providers() {
        let mut ids: Vec<_> = PROVIDERS
            .iter()
            .flat_map(|provider| provider.models)
            .map(|model| model.id)
            .collect();
        let total = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), total);
    }

    #[test]
    fn query_filters_by_model_id_case_insensitively() {
        let matches = filter_providers("OPUS");
        assert_eq!(matches.len(), 1);
        assert_eq!(
            selectable_ids(&matches, |provider| provider.supported),
            ["claude-opus-4-5"]
        );
    }

    #[test]
    fn unsupported_provider_is_never_navigable() {
        static UNSUPPORTED: CatalogProvider = CatalogProvider {
            name: "Someday",
            supported: false,
            models: &[],
        };
        let matches = [ProviderMatches {
            provider: &UNSUPPORTED,
            models: Vec::new(),
        }];
        assert!(selectable_ids(&matches, |provider| provider.supported).is_empty());
    }

    #[test]
    fn providers_that_arent_ready_are_skipped() {
        let matches = filter_providers("");
        let ids = selectable_ids(&matches, |provider| provider.name == "OpenCode Go");
        assert!(ids.contains(&"kimi-k3"));
        assert!(!ids.contains(&"claude-opus-4-5"));
    }

    #[test]
    fn no_match_returns_nothing() {
        assert!(filter_providers("zzz").is_empty());
    }
}
