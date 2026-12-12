//! The model selection kept in `SettingsState`. The settings file stores
//! it as plain text (a model id and a provider slug); what that text means
//! is decided here, where the providers and the catalog are known.

use super::ModelRef;
use crate::agent::provider::catalog::{find_model, DEFAULT_MODEL_ID};
use crate::agent::provider::KadeAgentProvider;
use crate::state::SettingsState;

impl SettingsState {
    /// The model picked via `/model`, with its provider.
    ///
    /// A selection saved before the provider was stored gets it from the
    /// catalog. One that can't be placed (nothing picked yet, an unknown
    /// provider, or an id the catalog doesn't know and no provider) is the
    /// default model. A live-only id with a known provider is kept as is.
    pub fn selected(&self) -> ModelRef {
        let provider = KadeAgentProvider::from_slug(&self.selected_provider).or_else(|| {
            let (provider, _) = find_model(&self.selected_model)?;
            KadeAgentProvider::from_catalog_name(provider.name)
        });
        match provider {
            Some(provider) if !self.selected_model.trim().is_empty() => {
                ModelRef::new(provider, self.selected_model.clone())
            }
            _ => ModelRef::new(KadeAgentProvider::Anthropic, DEFAULT_MODEL_ID),
        }
    }

    pub fn set_selected_model(&mut self, model: &ModelRef) {
        self.selected_model.clone_from(&model.id);
        self.selected_provider = model.provider.slug().to_string();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Settings as `settings.json` holding `json` would load.
    fn loaded(json: &str) -> SettingsState {
        serde_json::from_str(json).unwrap()
    }

    fn default_model() -> ModelRef {
        ModelRef::new(KadeAgentProvider::Anthropic, DEFAULT_MODEL_ID)
    }

    #[test]
    fn nothing_picked_is_the_default_model() {
        assert_eq!(SettingsState::default().selected(), default_model());
        assert_eq!(loaded(r#"{"font_size":16}"#).selected(), default_model());
    }

    #[test]
    fn unselectable_saved_model_falls_back_to_default() {
        assert_eq!(
            loaded(r#"{"selected_model":"gpt-5"}"#).selected(),
            default_model()
        );
    }

    #[test]
    fn a_selection_saved_without_its_provider_gets_it_from_the_catalog() {
        assert_eq!(
            loaded(r#"{"selected_model":"kimi-k3"}"#).selected(),
            ModelRef::new(KadeAgentProvider::OpenCodeGo, "kimi-k3")
        );
    }

    #[test]
    fn an_empty_provider_slug_is_filled_in_from_the_catalog() {
        assert_eq!(
            loaded(r#"{"selected_model":"glm-5.3","selected_provider":""}"#)
                .selected()
                .provider,
            KadeAgentProvider::OpenCodeGo
        );
    }

    #[test]
    fn a_live_only_model_survives_loading() {
        assert_eq!(
            loaded(r#"{"selected_model":"gpt-7-nova","selected_provider":"openai"}"#).selected(),
            ModelRef::new(KadeAgentProvider::OpenAi, "gpt-7-nova")
        );
    }

    #[test]
    fn an_unknown_provider_falls_back_to_the_default() {
        assert_eq!(
            loaded(r#"{"selected_model":"llama-9","selected_provider":"someday"}"#).selected(),
            default_model()
        );
    }

    #[test]
    fn a_default_selection_saved_by_an_earlier_version_still_loads() {
        let json =
            format!(r#"{{"selected_model":"{DEFAULT_MODEL_ID}","selected_provider":"anthropic"}}"#);
        assert_eq!(loaded(&json).selected(), default_model());
    }

    #[test]
    fn the_same_id_on_two_providers_stays_two_selections() {
        let mut settings = SettingsState::default();
        settings.set_selected_model(&ModelRef::new(KadeAgentProvider::OpenCodeGo, "gpt-6-luna"));
        assert_eq!(settings.selected().provider, KadeAgentProvider::OpenCodeGo);
        settings.set_selected_model(&ModelRef::new(KadeAgentProvider::OpenAi, "gpt-6-luna"));
        assert_eq!(settings.selected().provider, KadeAgentProvider::OpenAi);
    }

    #[test]
    fn the_provider_is_saved_as_its_slug() {
        let mut settings = SettingsState::default();
        settings.set_selected_model(&ModelRef::new(KadeAgentProvider::OpenCodeGo, "kimi-k3"));
        let json = serde_json::to_value(&settings).unwrap();
        assert_eq!(json["selected_provider"], "opencode-go");
        assert_eq!(json["selected_model"], "kimi-k3");
    }
}
