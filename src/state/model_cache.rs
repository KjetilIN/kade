//! `~/.kade/model-cache.json`: each provider's last fetched model list, so
//! the providers' model endpoints are called at most once a day per key
//! (#206). An entry belongs to the key it was fetched with — a changed key
//! makes it stale — but the key itself is never written here, only a hash.

use std::collections::BTreeMap;
use std::path::Path;

use crate::agent::core::KadeAgentProvider;
use crate::agent::models::FetchedModel;

use super::storage;

const FILENAME: &str = "model-cache.json";

/// How long a fetched list is used before it's fetched again.
pub const MAX_AGE_SECS: u64 = 24 * 60 * 60;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CachedModels {
    /// Unix seconds.
    pub fetched_at: u64,
    pub key_fingerprint: String,
    pub models: Vec<FetchedModel>,
}

impl CachedModels {
    /// Recent enough, and fetched with the key now in use.
    pub fn is_fresh(&self, now: u64, fingerprint: &str) -> bool {
        self.key_fingerprint == fingerprint && now.saturating_sub(self.fetched_at) < MAX_AGE_SECS
    }
}

/// Entries keyed by provider slug.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ModelCache {
    providers: BTreeMap<String, CachedModels>,
}

impl ModelCache {
    /// A missing or unreadable cache is just empty: everything gets fetched.
    pub fn load() -> Self {
        Self::load_from(&storage::base_dir())
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&storage::base_dir())
    }

    fn load_from(base: &Path) -> Self {
        let (cache, failure) = storage::load_from(&base.join(FILENAME));
        if let Some(failure) = failure {
            eprintln!("kade: ignoring the model cache: {}", failure.message);
        }
        cache
    }

    fn save_to(&self, base: &Path) -> std::io::Result<()> {
        storage::save_file_in(base, FILENAME, self)
    }

    pub fn get(&self, provider: KadeAgentProvider) -> Option<&CachedModels> {
        self.providers.get(provider.slug())
    }

    pub fn insert(&mut self, provider: KadeAgentProvider, entry: CachedModels) {
        self.providers.insert(provider.slug().to_string(), entry);
    }
}

/// A stable, non-reversible tag for an API key (64-bit FNV-1a), so a cache
/// entry can be matched to its key without storing the key.
pub fn key_fingerprint(api_key: &str) -> String {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let hash = api_key.bytes().fold(OFFSET, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(PRIME)
    });
    format!("{hash:016x}")
}

/// Now, in Unix seconds.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::fs;

    use super::*;
    use crate::agent::providers::ModelWire;

    fn entry(fetched_at: u64, key: &str) -> CachedModels {
        CachedModels {
            fetched_at,
            key_fingerprint: key_fingerprint(key),
            models: vec![FetchedModel::new(
                "gpt-6-sol",
                Some(ModelWire::OpenAiResponses),
            )],
        }
    }

    #[test]
    fn an_entry_is_fresh_for_a_day_with_the_same_key() {
        let cached = entry(1_000, "sk-a");
        let key = key_fingerprint("sk-a");
        assert!(cached.is_fresh(1_000, &key));
        assert!(cached.is_fresh(1_000 + MAX_AGE_SECS - 1, &key));
        assert!(!cached.is_fresh(1_000 + MAX_AGE_SECS, &key));
    }

    #[test]
    fn a_different_key_makes_an_entry_stale() {
        assert!(!entry(1_000, "sk-a").is_fresh(1_000, &key_fingerprint("sk-b")));
    }

    #[test]
    fn a_clock_behind_the_entry_still_counts_as_fresh() {
        assert!(entry(1_000, "sk-a").is_fresh(500, &key_fingerprint("sk-a")));
    }

    #[test]
    fn fingerprints_are_stable_and_hide_the_key() {
        // Pinned so a toolchain change can't silently invalidate every cache.
        assert_eq!(key_fingerprint(""), "cbf29ce484222325");
        assert_eq!(key_fingerprint("a"), "af63dc4c8601ec8c");
        assert_ne!(key_fingerprint("sk-a"), key_fingerprint("sk-b"));
        assert!(!key_fingerprint("sk-secret").contains("secret"));
    }

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kade-model-cache-{name}-{}-{}",
            std::process::id(),
            now_secs()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn save_then_load_round_trips() {
        let base = temp_dir("roundtrip");
        let mut cache = ModelCache::default();
        cache.insert(KadeAgentProvider::OpenAi, entry(42, "sk-a"));
        cache.save_to(&base).unwrap();

        let loaded = ModelCache::load_from(&base);

        assert_eq!(loaded, cache);
        assert_eq!(
            loaded.get(KadeAgentProvider::OpenAi),
            Some(&entry(42, "sk-a"))
        );
        assert_eq!(loaded.get(KadeAgentProvider::Anthropic), None);
        let written = fs::read_to_string(base.join(FILENAME)).unwrap();
        assert!(written.contains("\"openai\""));
        assert!(!written.contains("sk-a"), "the key itself is never stored");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_missing_or_corrupt_cache_is_empty() {
        let base = temp_dir("corrupt");
        assert_eq!(ModelCache::load_from(&base), ModelCache::default());
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join(FILENAME), "not json").unwrap();
        assert_eq!(ModelCache::load_from(&base), ModelCache::default());
        let _ = fs::remove_dir_all(&base);
    }
}
