//! The app-wide model lists the `/model` picker and agent turns read (#206).
//! Seeded from the on-disk cache at startup, so the picker is never empty;
//! a provider is only fetched when it has a key and its cached list is
//! missing, more than a day old, or from a different key. Opening the
//! picker never fetches.

use dioxus::prelude::*;

use crate::agent::models::cache::{key_fingerprint, CachedModels, ModelCache};
use crate::agent::models::{fetch_models, ProviderModels};
use crate::agent::{ApiKeySource, KadeAgentProvider, ProviderKeySources};
use crate::state::now_secs;

#[derive(Clone, Copy)]
pub struct ModelLists(pub Signal<Vec<ProviderModels>>);

impl ModelLists {
    /// `provider`'s current list.
    pub fn get(self, provider: KadeAgentProvider) -> Option<ProviderModels> {
        self.0
            .read()
            .iter()
            .find(|list| list.provider == provider)
            .cloned()
    }
}

/// Lists from the cache, or the catalog for a provider without one.
fn initial_lists(cache: &ModelCache) -> Vec<ProviderModels> {
    KadeAgentProvider::ALL
        .into_iter()
        .map(|provider| {
            ProviderModels::build(
                provider,
                cache.get(provider).map(|cached| cached.models.as_slice()),
            )
        })
        .collect()
}

/// Provides [`ModelLists`] and keeps it current: re-checked whenever a key
/// is saved or removed (`provider_keys` changes).
pub fn use_model_lists_provider(provider_keys: Signal<ProviderKeySources>) -> ModelLists {
    let cache = use_signal(ModelCache::load);
    let lists = use_context_provider(|| ModelLists(Signal::new(initial_lists(&cache.peek()))));

    use_effect(move || {
        let keys = provider_keys();
        for provider in KadeAgentProvider::ALL {
            if keys.get(provider) == ApiKeySource::Missing {
                continue;
            }
            let Some(api_key) = provider.load_api_key() else {
                continue;
            };
            let fingerprint = key_fingerprint(&api_key);
            let fresh = cache
                .peek()
                .get(provider)
                .is_some_and(|cached| cached.is_fresh(now_secs(), &fingerprint));
            let in_flight = lists.get(provider).is_some_and(|list| list.refreshing);
            if fresh || in_flight {
                continue;
            }
            set_refreshing(lists, provider, true);
            spawn(refresh(lists, cache, provider, api_key, fingerprint));
        }
    });

    lists
}

/// Fetches `provider`'s list and stores it. On failure the list it already
/// shows (cached or catalog) stays, and nothing is cached, so the next
/// start tries again.
// Holds signals across awaits; only ever spawned on Dioxus's local runtime.
#[allow(clippy::future_not_send)]
async fn refresh(
    lists: ModelLists,
    mut cache: Signal<ModelCache>,
    provider: KadeAgentProvider,
    api_key: String,
    fingerprint: String,
) {
    match fetch_models(provider, api_key, rig_reqwest::shared()).await {
        Ok(models) => {
            let mut next = lists.0;
            next.with_mut(|all| {
                if let Some(list) = all.iter_mut().find(|list| list.provider == provider) {
                    *list = ProviderModels::build(provider, Some(&models));
                }
            });
            cache.with_mut(|cache| {
                cache.insert(
                    provider,
                    CachedModels {
                        fetched_at: now_secs(),
                        key_fingerprint: fingerprint,
                        models,
                    },
                );
            });
            if let Err(error) = cache.peek().save() {
                eprintln!("kade: couldn't save the model cache: {error}");
            }
        }
        Err(error) => {
            eprintln!(
                "kade: couldn't fetch {}'s models: {error}",
                provider.display_name()
            );
            set_refreshing(lists, provider, false);
        }
    }
}

fn set_refreshing(lists: ModelLists, provider: KadeAgentProvider, refreshing: bool) {
    let mut all = lists.0;
    all.with_mut(|all| {
        if let Some(list) = all.iter_mut().find(|list| list.provider == provider) {
            list.refreshing = refreshing;
        }
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::agent::models::{FetchedModel, ListSource};
    use crate::agent::provider::catalog::ModelWire;

    #[test]
    fn providers_without_a_cached_list_start_from_the_catalog() {
        let mut cache = ModelCache::default();
        cache.insert(
            KadeAgentProvider::OpenAi,
            CachedModels {
                fetched_at: 0,
                key_fingerprint: key_fingerprint("sk-a"),
                models: vec![FetchedModel::new(
                    "gpt-7-nova",
                    Some(ModelWire::OpenAiResponses),
                )],
            },
        );

        let lists = initial_lists(&cache);

        assert_eq!(lists.len(), KadeAgentProvider::ALL.len());
        let openai = lists
            .iter()
            .find(|list| list.provider == KadeAgentProvider::OpenAi)
            .unwrap();
        assert_eq!(openai.source, ListSource::Live);
        assert!(openai.find("gpt-7-nova").is_some());
        let anthropic = lists
            .iter()
            .find(|list| list.provider == KadeAgentProvider::Anthropic)
            .unwrap();
        assert_eq!(anthropic.source, ListSource::Catalog);
    }
}
