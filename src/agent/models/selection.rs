//! The model the agent talks to: provider, model id and wire together.

use super::{ModelRef, ProviderModels};
use crate::agent::provider::catalog::curated_models;
#[cfg(test)]
use crate::agent::provider::catalog::find_model;
use crate::agent::provider::{KadeAgentProvider, ModelWire};

/// Provider and model always change together, so they're one value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSelection {
    pub provider: KadeAgentProvider,
    pub model_id: String,
    pub wire: ModelWire,
}

impl ModelSelection {
    /// The selection for `model`. Its wire comes from the provider's current
    /// list (live or cached), else the catalog, else the provider's default —
    /// so a model the provider no longer lists still resolves.
    pub fn resolve(model: &ModelRef, lists: &[ProviderModels]) -> Self {
        let wire = lists
            .iter()
            .find(|list| list.provider == model.provider)
            .and_then(|list| list.find(&model.id))
            .map(|entry| entry.wire)
            .or_else(|| {
                curated_models(model.provider)
                    .iter()
                    .find(|curated| curated.id == model.id)
                    .map(|curated| curated.wire)
            })
            .unwrap_or_else(|| model.provider.default_wire());
        Self {
            provider: model.provider,
            model_id: model.id.clone(),
            wire,
        }
    }

    /// The selection for a catalog model id, whichever provider lists it
    /// first; `None` for an id the catalog doesn't know.
    #[cfg(test)]
    pub fn for_model_id(model_id: &str) -> Option<Self> {
        let (provider, model) = find_model(model_id)?;
        Some(Self {
            provider: KadeAgentProvider::from_catalog_name(provider.name)?,
            model_id: model_id.to_string(),
            wire: model.wire,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::agent::models::FetchedModel;
    use crate::agent::provider::catalog::DEFAULT_MODEL_ID;

    #[test]
    fn a_selection_takes_its_wire_from_the_live_list_then_the_catalog_then_the_default() {
        let go = KadeAgentProvider::OpenCodeGo;
        let live = [FetchedModel::new("minimax-m3", Some(ModelWire::OpenAiChat))];
        let lists = [ProviderModels::build(go, Some(&live))];

        let from_live = ModelSelection::resolve(&ModelRef::new(go, "minimax-m3"), &lists);
        assert_eq!(from_live.wire, ModelWire::OpenAiChat);
        let from_catalog = ModelSelection::resolve(&ModelRef::new(go, "qwen3.8-max"), &lists);
        assert_eq!(from_catalog.wire, ModelWire::Anthropic);
        let unknown = ModelSelection::resolve(&ModelRef::new(go, "brand-new"), &lists);
        assert_eq!(unknown.wire, ModelWire::OpenAiChat);
        let openai =
            ModelSelection::resolve(&ModelRef::new(KadeAgentProvider::OpenAi, "gpt-7-nova"), &[]);
        assert_eq!(openai.wire, ModelWire::OpenAiResponses);
    }

    #[test]
    fn the_same_id_resolves_per_provider() {
        let go = ModelSelection::resolve(
            &ModelRef::new(KadeAgentProvider::OpenCodeGo, "gpt-6-luna"),
            &[],
        );
        let openai =
            ModelSelection::resolve(&ModelRef::new(KadeAgentProvider::OpenAi, "gpt-6-luna"), &[]);
        assert_eq!(go.provider, KadeAgentProvider::OpenCodeGo);
        assert_eq!(openai.provider, KadeAgentProvider::OpenAi);
        assert_eq!(openai.wire, ModelWire::OpenAiResponses);
    }

    #[test]
    fn catalog_model_ids_map_to_their_provider() {
        let selection = ModelSelection::for_model_id(DEFAULT_MODEL_ID);
        assert_eq!(
            selection,
            Some(ModelSelection {
                provider: KadeAgentProvider::Anthropic,
                model_id: DEFAULT_MODEL_ID.into(),
                wire: ModelWire::Anthropic,
            })
        );
    }

    #[test]
    fn opencode_go_models_carry_their_wire() {
        let chat = ModelSelection::for_model_id("kimi-k3").unwrap();
        assert_eq!(chat.provider, KadeAgentProvider::OpenCodeGo);
        assert_eq!(chat.wire, ModelWire::OpenAiChat);
        let messages = ModelSelection::for_model_id("minimax-m3").unwrap();
        assert_eq!(messages.provider, KadeAgentProvider::OpenCodeGo);
        assert_eq!(messages.wire, ModelWire::Anthropic);
    }

    #[test]
    fn unknown_or_unsupported_model_ids_have_no_selection() {
        assert_eq!(ModelSelection::for_model_id("gpt-5"), None);
        assert_eq!(ModelSelection::for_model_id("OpenAI"), None);
        assert_eq!(ModelSelection::for_model_id(""), None);
    }
}
