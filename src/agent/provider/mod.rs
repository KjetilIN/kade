//! The model providers Kade talks to, and how each one's models are built.

mod anthropic;
pub mod catalog;
mod keys;
mod listing;
pub mod openai;
pub mod opencode;

use rig::driver::DynModel;
use rig::http_client::DynHttpClient;
use rig::operation::Completion;

pub use catalog::ModelWire;
pub use keys::{validate_api_key, ApiKeySource, ProviderKeySources};
pub use listing::{FetchError, FetchedModel};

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

    /// Maps a provider name from the catalog in `catalog.rs`.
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

    /// Whether requests carry the conversation's session id, so a new
    /// conversation needs a rebuilt model.
    pub(crate) const fn uses_sessions(self) -> bool {
        matches!(self, Self::OpenCodeGo)
    }

    /// `model_id` over `wire` with `api_key`. `session_id` names the
    /// conversation, for providers that cache prompts per session.
    pub(crate) fn build_model(
        self,
        model_id: &str,
        wire: ModelWire,
        api_key: String,
        session_id: &str,
    ) -> DynModel<Completion> {
        match self {
            Self::Anthropic => anthropic::build_model(model_id, api_key),
            Self::OpenCodeGo => opencode::build_model(wire, model_id, api_key, session_id),
            Self::OpenAi => openai::build_model(model_id, api_key),
        }
    }

    /// Every model `api_key` can use, as this provider's listing reports
    /// them (unfiltered; see `models::fetch_models`).
    pub(crate) async fn list_models(
        self,
        api_key: String,
        http: DynHttpClient,
    ) -> Result<Vec<FetchedModel>, FetchError> {
        match self {
            Self::Anthropic => anthropic::list_models(api_key, http).await,
            Self::OpenAi => openai::list_models(api_key, http).await,
            Self::OpenCodeGo => opencode::list_models(api_key, http).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use catalog::PROVIDERS;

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
    fn slugs_round_trip_and_are_unique() {
        for provider in KadeAgentProvider::ALL {
            assert_eq!(
                KadeAgentProvider::from_slug(provider.slug()),
                Some(provider)
            );
        }
        assert_eq!(KadeAgentProvider::from_slug("Anthropic"), None);
        assert_eq!(KadeAgentProvider::from_slug(""), None);
    }

    #[test]
    fn credential_ids_are_stable() {
        // Saved keys are looked up by these ids, so they must never change.
        assert_eq!(
            KadeAgentProvider::Anthropic.credential_id(),
            "agent-provider:anthropic"
        );
        assert_eq!(
            KadeAgentProvider::OpenCodeGo.credential_id(),
            "agent-provider:opencode-go"
        );
        assert_eq!(
            KadeAgentProvider::OpenAi.credential_id(),
            "agent-provider:openai"
        );
    }

    #[test]
    fn only_opencode_go_uses_sessions() {
        assert!(KadeAgentProvider::OpenCodeGo.uses_sessions());
        assert!(!KadeAgentProvider::Anthropic.uses_sessions());
        assert!(!KadeAgentProvider::OpenAi.uses_sessions());
    }

    #[test]
    fn every_catalog_model_builds_without_a_network_call() {
        for provider in PROVIDERS.iter().filter(|provider| provider.supported) {
            let kade_provider = KadeAgentProvider::from_catalog_name(provider.name)
                .expect("supported providers map to a provider");
            for model in provider.models {
                let built = kade_provider.build_model(model.id, model.wire, "sk-test".into(), "s");
                assert_eq!(built.id(), Some(model.id));
            }
        }
    }
}
