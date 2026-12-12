//! What a provider's model listing returns: the models it serves, or why
//! the listing failed. `agent::models` merges these with the catalog.

use super::ModelWire;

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

/// Why a model listing failed.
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
