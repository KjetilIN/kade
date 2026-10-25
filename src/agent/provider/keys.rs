//! Provider API keys: from the provider's environment variable, else the
//! OS credential store.

use super::KadeAgentProvider;
use crate::secrets::{delete_credential, load_credential, save_credential, CredentialError};

impl KadeAgentProvider {
    /// The API key from the environment, else the OS credential store.
    pub fn load_api_key(self) -> Option<String> {
        std::env::var(self.api_key_env_var())
            .ok()
            .filter(|key| !key.is_empty())
            .or_else(|| load_credential(self.credential_id()).ok())
    }

    pub fn save_api_key(self, api_key: &str) -> Result<(), CredentialError> {
        save_credential(self.credential_id(), api_key)
    }

    pub fn delete_api_key(self) -> Result<(), CredentialError> {
        delete_credential(self.credential_id())
    }

    /// Whether a key is saved in the OS credential store (ignoring the
    /// environment).
    pub fn has_stored_api_key(self) -> bool {
        load_credential(self.credential_id()).is_ok()
    }

    /// Where the key `load_api_key` would use comes from.
    pub fn api_key_source(self) -> ApiKeySource {
        let env_key = std::env::var(self.api_key_env_var()).ok();
        ApiKeySource::resolve(env_key.as_deref(), self.has_stored_api_key())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiKeySource {
    /// The provider's environment variable, which wins over a saved key.
    Environment,
    Keychain,
    Missing,
}

impl ApiKeySource {
    /// Mirrors `load_api_key`'s precedence: a non-empty environment
    /// variable, then a saved key.
    pub fn resolve(env_key: Option<&str>, stored: bool) -> Self {
        if env_key.is_some_and(|key| !key.is_empty()) {
            Self::Environment
        } else if stored {
            Self::Keychain
        } else {
            Self::Missing
        }
    }
}

/// Where each provider's key comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderKeySources {
    anthropic: ApiKeySource,
    opencode_go: ApiKeySource,
    openai: ApiKeySource,
}

impl ProviderKeySources {
    /// Reads every provider's key source now.
    pub fn load() -> Self {
        Self {
            anthropic: KadeAgentProvider::Anthropic.api_key_source(),
            opencode_go: KadeAgentProvider::OpenCodeGo.api_key_source(),
            openai: KadeAgentProvider::OpenAi.api_key_source(),
        }
    }

    pub const fn get(self, provider: KadeAgentProvider) -> ApiKeySource {
        match provider {
            KadeAgentProvider::Anthropic => self.anthropic,
            KadeAgentProvider::OpenCodeGo => self.opencode_go,
            KadeAgentProvider::OpenAi => self.openai,
        }
    }

    pub const fn set(&mut self, provider: KadeAgentProvider, source: ApiKeySource) {
        match provider {
            KadeAgentProvider::Anthropic => self.anthropic = source,
            KadeAgentProvider::OpenCodeGo => self.opencode_go = source,
            KadeAgentProvider::OpenAi => self.openai = source,
        }
    }
}

/// Cleans up a pasted API key: surrounding whitespace is dropped, an empty
/// key or one with whitespace inside is rejected.
pub fn validate_api_key(input: &str) -> Result<String, &'static str> {
    let key = input.trim();
    if key.is_empty() {
        Err("Paste an API key first.")
    } else if key.contains(char::is_whitespace) {
        Err("An API key can't contain spaces or line breaks.")
    } else {
        Ok(key.to_string())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn api_keys_are_trimmed_and_checked() {
        assert_eq!(
            validate_api_key("  sk-ant-123\n"),
            Ok("sk-ant-123".to_string())
        );
        assert_eq!(validate_api_key(""), Err("Paste an API key first."));
        assert_eq!(validate_api_key("   "), Err("Paste an API key first."));
        assert_eq!(
            validate_api_key("sk-ant 123"),
            Err("An API key can't contain spaces or line breaks.")
        );
        assert!(validate_api_key("sk\tant").is_err());
    }

    #[test]
    fn the_environment_wins_over_a_saved_key() {
        assert_eq!(
            ApiKeySource::resolve(Some("sk"), true),
            ApiKeySource::Environment
        );
        assert_eq!(
            ApiKeySource::resolve(Some("sk"), false),
            ApiKeySource::Environment
        );
        assert_eq!(
            ApiKeySource::resolve(Some(""), true),
            ApiKeySource::Keychain
        );
        assert_eq!(ApiKeySource::resolve(None, true), ApiKeySource::Keychain);
        assert_eq!(ApiKeySource::resolve(None, false), ApiKeySource::Missing);
    }

    #[test]
    fn key_sources_are_kept_per_provider() {
        let mut sources = ProviderKeySources {
            anthropic: ApiKeySource::Missing,
            opencode_go: ApiKeySource::Missing,
            openai: ApiKeySource::Missing,
        };
        sources.set(KadeAgentProvider::OpenCodeGo, ApiKeySource::Keychain);
        sources.set(KadeAgentProvider::OpenAi, ApiKeySource::Environment);

        assert_eq!(
            sources.get(KadeAgentProvider::Anthropic),
            ApiKeySource::Missing
        );
        assert_eq!(
            sources.get(KadeAgentProvider::OpenCodeGo),
            ApiKeySource::Keychain
        );
        assert_eq!(
            sources.get(KadeAgentProvider::OpenAi),
            ApiKeySource::Environment
        );
    }

    // The only test that touches this provider's credential id, so it can't
    // race another test over the shared fake keychain.
    #[test]
    fn saved_keys_round_trip_through_the_keychain() {
        let provider = KadeAgentProvider::Anthropic;
        provider.save_api_key("sk-ant-test").unwrap();
        assert!(provider.has_stored_api_key());

        provider.delete_api_key().unwrap();
        assert!(!provider.has_stored_api_key());
    }
}
