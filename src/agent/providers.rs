//! Mock provider/model catalog. There are no real providers yet, so this is
//! a fixed list the model picker renders against; a provider that isn't
//! `configured` is listed but none of its models can ever be selected.

#[derive(Debug, PartialEq, Eq)]
pub struct MockModel {
    pub id: &'static str,
    pub description: &'static str,
}

#[derive(Debug, PartialEq, Eq)]
pub struct MockProvider {
    pub name: &'static str,
    pub configured: bool,
    pub models: &'static [MockModel],
}

pub const DEFAULT_MODEL_ID: &str = "claude-sonnet-4-5";

pub const MOCK_PROVIDERS: &[MockProvider] = &[
    MockProvider {
        name: "Anthropic",
        configured: true,
        models: &[
            MockModel {
                id: "claude-sonnet-4-5",
                description: "Balanced — fast enough for most queries",
            },
            MockModel {
                id: "claude-opus-4-5",
                description: "Most capable — slower, best for hard schemas",
            },
            MockModel {
                id: "claude-haiku-4-5",
                description: "Fastest — simple lookups and quick questions",
            },
        ],
    },
    MockProvider {
        name: "OpenAI",
        configured: false,
        models: &[],
    },
];

/// Whether `id` belongs to a configured provider — the only models that
/// may ever be selected.
pub fn is_selectable(id: &str) -> bool {
    MOCK_PROVIDERS
        .iter()
        .filter(|provider| provider.configured)
        .flat_map(|provider| provider.models)
        .any(|model| model.id == id)
}

#[derive(Debug, PartialEq, Eq)]
pub struct ProviderMatches {
    pub provider: &'static MockProvider,
    pub models: Vec<&'static MockModel>,
}

/// Providers (and their models) matching `query`, case-insensitively: a
/// provider whose name matches keeps all its models, otherwise only models
/// whose id matches are kept. An empty query matches everything.
pub fn filter_providers(query: &str) -> Vec<ProviderMatches> {
    let query = query.trim().to_lowercase();
    MOCK_PROVIDERS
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

/// The ids keyboard navigation moves through, in display order — models of
/// unconfigured providers are skipped.
pub fn selectable_ids(matches: &[ProviderMatches]) -> Vec<&'static str> {
    matches
        .iter()
        .filter(|group| group.provider.configured)
        .flat_map(|group| group.models.iter().map(|model| model.id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_model_is_selectable() {
        assert!(is_selectable(DEFAULT_MODEL_ID));
    }

    #[test]
    fn unknown_and_unconfigured_ids_are_not_selectable() {
        assert!(!is_selectable("gpt-5"));
        assert!(!is_selectable("OpenAI"));
        assert!(!is_selectable(""));
    }

    #[test]
    fn empty_query_lists_every_provider() {
        let matches = filter_providers("");
        assert_eq!(matches.len(), MOCK_PROVIDERS.len());
        assert_eq!(
            selectable_ids(&matches),
            ["claude-sonnet-4-5", "claude-opus-4-5", "claude-haiku-4-5"]
        );
    }

    #[test]
    fn query_filters_by_model_id_case_insensitively() {
        let matches = filter_providers("OPUS");
        assert_eq!(matches.len(), 1);
        assert_eq!(selectable_ids(&matches), ["claude-opus-4-5"]);
    }

    #[test]
    fn unconfigured_provider_is_listed_but_never_navigable() {
        let matches = filter_providers("openai");
        assert_eq!(matches.len(), 1);
        assert!(!matches[0].provider.configured);
        assert!(selectable_ids(&matches).is_empty());
    }

    #[test]
    fn no_match_returns_nothing() {
        assert!(filter_providers("zzz").is_empty());
    }
}
