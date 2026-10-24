//! Anthropic: its Claude models, all over the Messages API.

use rig::driver::DynModel;
use rig::http_client::DynHttpClient;
use rig::operation::Completion;
use rig::providers::anthropic::{Anthropic, AnthropicConfig};

use super::ModelWire;
use crate::agent::models::{FetchError, FetchedModel};

pub fn build_model(model_id: &str, api_key: String) -> DynModel<Completion> {
    Anthropic::new(api_key).completion(model_id).erase()
}

/// Every model the key can use, from `GET /v1/models`.
pub async fn list_models(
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
