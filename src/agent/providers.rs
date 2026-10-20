//! The curated provider/model catalog: the fallback model list when a
//! provider's live one isn't available, and the source of descriptions for
//! it (see `models.rs`). Each model records which wire format its provider
//! serves it over, since OpenCode Go mixes OpenAI- and Anthropic-shaped
//! endpoints and OpenAI's own models go over its Responses API.

use crate::agent::core::KadeAgentProvider;

/// The API shape a model is called through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

/// `provider`'s curated models: the fallback list and the source of
/// descriptions for its live one.
pub fn curated_models(provider: KadeAgentProvider) -> &'static [CatalogModel] {
    PROVIDERS
        .iter()
        .find(|entry| entry.name == provider.display_name())
        .map_or(&[], |entry| entry.models)
}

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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn openai_models_are_selectable_over_responses() {
        for id in ["gpt-6.1-sol", "gpt-6-sol", "gpt-6-luna"] {
            let (provider, model) = find_model(id).unwrap();
            assert_eq!(provider.name, "OpenAI");
            assert_eq!(model.wire, ModelWire::OpenAiResponses);
        }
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
    fn every_provider_has_curated_models_and_the_default_is_one() {
        for provider in KadeAgentProvider::ALL {
            assert!(!curated_models(provider).is_empty(), "{provider:?}");
        }
        assert!(curated_models(KadeAgentProvider::Anthropic)
            .iter()
            .any(|model| model.id == DEFAULT_MODEL_ID));
    }
}
