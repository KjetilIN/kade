//! The vault: every secret in one credential-store entry, read once at
//! unlock and served from memory after that.

use std::collections::BTreeMap;

use super::store::{Store, StoreError};

/// The one entry holding every secret.
pub const VAULT_ACCOUNT: &str = "vault";

/// Version of the [`VaultFile`] format.
const VAULT_FILE_VERSION: u32 = 1;

/// The vault entry as stored.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct VaultFile {
    pub version: u32,
    pub secrets: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultState {
    /// Not read yet: secrets can't be loaded or saved.
    Locked,
    Unlocked(BTreeMap<String, String>),
    /// There's no store: nothing is loaded, and saves fail so callers fall
    /// back to keeping the secret elsewhere (see `ConnectionInfo`).
    Unavailable,
}

/// Why a secret couldn't be loaded, saved or deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialError {
    /// kade hasn't been unlocked yet.
    Locked,
    /// There's no system credential store on this machine.
    Unavailable,
    /// Nothing is saved under this id.
    Missing,
    /// Writing the vault back failed.
    Store(StoreError),
}

impl std::fmt::Display for CredentialError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Locked => write!(f, "kade is locked"),
            Self::Unavailable => write!(f, "no system credential store is available"),
            Self::Missing => write!(f, "no saved secret for this id"),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for CredentialError {}

/// What an unlock did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnlockOutcome {
    /// Secrets moved from their old separate entries into the vault.
    pub migrated: usize,
    /// Old entries that exist but couldn't be read; those secrets need
    /// entering again.
    pub unreadable: Vec<String>,
}

pub struct Vault {
    store: Box<dyn Store>,
    pub(super) state: VaultState,
}

impl Vault {
    pub fn new(store: Box<dyn Store>) -> Self {
        Self {
            store,
            state: VaultState::Locked,
        }
    }

    /// Reads the vault entry once. Without one, moves the secrets saved
    /// under `legacy_ids` (one entry each, before the vault) into a new
    /// vault and deletes those entries.
    pub fn unlock(&mut self, legacy_ids: &[String]) -> Result<UnlockOutcome, StoreError> {
        let saved = self.store.get(VAULT_ACCOUNT).inspect_err(|error| {
            if matches!(error, StoreError::Unavailable(_)) {
                self.state = VaultState::Unavailable;
            }
        })?;
        if let Some(json) = saved {
            let file: VaultFile = serde_json::from_str(&json).map_err(|e| {
                StoreError::Failed(format!("the saved secrets couldn't be read: {e}"))
            })?;
            self.state = VaultState::Unlocked(file.secrets);
            return Ok(UnlockOutcome::default());
        }

        let (secrets, unreadable) = self.read_legacy(legacy_ids);
        self.write(&secrets)?;
        for id in secrets.keys() {
            // Best effort: a leftover entry is harmless once the vault has it.
            let _ = self.store.delete(id);
        }
        let outcome = UnlockOutcome {
            migrated: secrets.len(),
            unreadable,
        };
        self.state = VaultState::Unlocked(secrets);
        Ok(outcome)
    }

    /// The secrets still saved as separate entries, and the ids whose entry
    /// couldn't be read.
    fn read_legacy(&self, legacy_ids: &[String]) -> (BTreeMap<String, String>, Vec<String>) {
        let mut secrets = BTreeMap::new();
        let mut unreadable = Vec::new();
        for id in legacy_ids {
            match self.store.get(id) {
                Ok(Some(secret)) => {
                    secrets.insert(id.clone(), secret);
                }
                Ok(None) => {}
                Err(_) => unreadable.push(id.clone()),
            }
        }
        (secrets, unreadable)
    }

    const fn unlocked(&self) -> Result<&BTreeMap<String, String>, CredentialError> {
        match &self.state {
            VaultState::Unlocked(secrets) => Ok(secrets),
            VaultState::Locked => Err(CredentialError::Locked),
            VaultState::Unavailable => Err(CredentialError::Unavailable),
        }
    }

    pub fn load(&self, id: &str) -> Result<String, CredentialError> {
        self.unlocked()?
            .get(id)
            .cloned()
            .ok_or(CredentialError::Missing)
    }

    pub fn save(&mut self, id: &str, secret: &str) -> Result<(), CredentialError> {
        let mut next = self.unlocked()?.clone();
        next.insert(id.to_string(), secret.to_string());
        self.replace(next)
    }

    /// Removes `id`'s secret. A missing one is not an error, and doesn't
    /// write the vault.
    pub fn delete(&mut self, id: &str) -> Result<(), CredentialError> {
        let secrets = self.unlocked()?;
        if !secrets.contains_key(id) {
            return Ok(());
        }
        let mut next = secrets.clone();
        next.remove(id);
        self.replace(next)
    }

    /// Writes `secrets` to the store, then serves them from memory.
    fn replace(&mut self, secrets: BTreeMap<String, String>) -> Result<(), CredentialError> {
        self.write(&secrets).map_err(CredentialError::Store)?;
        self.state = VaultState::Unlocked(secrets);
        Ok(())
    }

    fn write(&self, secrets: &BTreeMap<String, String>) -> Result<(), StoreError> {
        let file = VaultFile {
            version: VAULT_FILE_VERSION,
            secrets: secrets.clone(),
        };
        let json = serde_json::to_string(&file)
            .map_err(|e| StoreError::Failed(format!("couldn't encode the secrets: {e}")))?;
        self.store.set(VAULT_ACCOUNT, &json)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::memory::MemoryStore;
    use super::*;

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| (*id).to_string()).collect()
    }

    fn unlocked(store: &MemoryStore) -> Vault {
        let mut vault = Vault::new(Box::new(store.clone()));
        vault.unlock(&[]).unwrap();
        vault
    }

    #[test]
    fn a_locked_vault_neither_loads_nor_saves() {
        let mut vault = Vault::new(Box::new(MemoryStore::default()));
        assert_eq!(vault.load("x"), Err(CredentialError::Locked));
        assert_eq!(vault.save("x", "y"), Err(CredentialError::Locked));
        assert_eq!(vault.delete("x"), Err(CredentialError::Locked));
    }

    #[test]
    fn credential_errors_keep_their_wording() {
        assert_eq!(CredentialError::Locked.to_string(), "kade is locked");
        assert_eq!(
            CredentialError::Unavailable.to_string(),
            "no system credential store is available"
        );
        assert_eq!(
            CredentialError::Missing.to_string(),
            "no saved secret for this id"
        );
        assert_eq!(
            CredentialError::Store(StoreError::Failed("x".into())).to_string(),
            "the system credential store failed: x"
        );
    }

    #[test]
    fn unlocking_reads_the_vault_once_and_serves_from_memory() {
        let store = MemoryStore::with(&[(
            VAULT_ACCOUNT,
            r#"{"version":1,"secrets":{"project-1":"pw"}}"#,
        )]);
        let mut vault = Vault::new(Box::new(store.clone()));
        assert_eq!(
            vault.unlock(&ids(&["project-1"])),
            Ok(UnlockOutcome::default())
        );
        assert_eq!(vault.load("project-1").as_deref(), Ok("pw"));
        assert_eq!(store.writes(), 0, "an existing vault isn't rewritten");

        vault.save("agent-provider:openai", "sk").unwrap();
        vault.delete("project-1").unwrap();
        vault.delete("project-1").unwrap();
        assert_eq!(
            store.writes(),
            2,
            "one write per change, none for a no-op delete"
        );
        let saved: VaultFile =
            serde_json::from_str(&store.get_raw(VAULT_ACCOUNT).unwrap()).unwrap();
        assert_eq!(saved.version, 1);
        assert_eq!(
            saved.secrets,
            BTreeMap::from([("agent-provider:openai".to_string(), "sk".to_string())])
        );
    }

    #[test]
    fn a_missing_secret_is_reported_as_missing() {
        let vault = unlocked(&MemoryStore::default());
        assert_eq!(vault.load("nope"), Err(CredentialError::Missing));
    }

    #[test]
    fn saving_overwrites_an_existing_secret() {
        let store = MemoryStore::default();
        let mut vault = unlocked(&store);
        vault.save("id", "first").unwrap();
        vault.save("id", "second").unwrap();
        assert_eq!(vault.load("id").as_deref(), Ok("second"));
    }

    #[test]
    fn a_failed_write_keeps_the_previous_secrets() {
        let mut store = MemoryStore::default();
        let mut vault = unlocked(&store);
        vault.save("id", "kept").unwrap();

        store.fail = Some(StoreError::Failed("disk full".into()));
        let mut failing = Vault::new(Box::new(store));
        failing.state = vault.state.clone();
        assert!(matches!(
            failing.save("id", "lost"),
            Err(CredentialError::Store(_))
        ));
        assert!(matches!(
            failing.delete("id"),
            Err(CredentialError::Store(_))
        ));
        assert_eq!(failing.load("id").as_deref(), Ok("kept"));
    }

    #[test]
    fn a_corrupt_vault_entry_fails_the_unlock() {
        let store = MemoryStore::with(&[(VAULT_ACCOUNT, "not json")]);
        let mut vault = Vault::new(Box::new(store));
        assert!(matches!(vault.unlock(&[]), Err(StoreError::Failed(_))));
        assert_eq!(vault.state, VaultState::Locked);
    }

    #[test]
    fn the_first_unlock_moves_old_entries_into_the_vault() {
        let mut store = MemoryStore::with(&[
            ("project-1", "pw1"),
            ("agent-provider:anthropic", "key"),
            ("project-denied", "pw2"),
        ]);
        store.unreadable = ids(&["project-denied"]);
        let mut vault = Vault::new(Box::new(store.clone()));
        let outcome = vault
            .unlock(&ids(&[
                "project-1",
                "project-missing",
                "agent-provider:anthropic",
                "project-denied",
            ]))
            .unwrap();
        assert_eq!(outcome.migrated, 2);
        assert_eq!(outcome.unreadable, ids(&["project-denied"]));
        assert_eq!(vault.load("project-1").as_deref(), Ok("pw1"));
        assert_eq!(vault.load("agent-provider:anthropic").as_deref(), Ok("key"));
        assert_eq!(
            store.get_raw("project-1"),
            None,
            "moved entries are deleted"
        );
        assert_eq!(
            store.get_raw("project-denied").as_deref(),
            Some("pw2"),
            "unreadable ones stay"
        );

        // The next launch finds the vault and doesn't migrate again.
        let mut next = Vault::new(Box::new(store));
        assert_eq!(
            next.unlock(&ids(&["project-denied"])),
            Ok(UnlockOutcome::default())
        );
        assert_eq!(next.load("project-1").as_deref(), Ok("pw1"));
    }

    #[test]
    fn a_missing_store_makes_the_vault_unavailable() {
        let store = MemoryStore {
            fail: Some(StoreError::Unavailable("no Secret Service".into())),
            ..MemoryStore::default()
        };
        let mut vault = Vault::new(Box::new(store));
        assert!(matches!(vault.unlock(&[]), Err(StoreError::Unavailable(_))));
        assert_eq!(vault.state, VaultState::Unavailable);
        assert_eq!(
            vault.save("x", "y"),
            Err(CredentialError::Unavailable),
            "callers fall back when saving fails"
        );
    }

    #[test]
    fn a_denied_read_keeps_the_vault_locked() {
        let store = MemoryStore {
            fail: Some(StoreError::Failed("user denied access".into())),
            ..MemoryStore::default()
        };
        let mut vault = Vault::new(Box::new(store));
        assert!(matches!(vault.unlock(&[]), Err(StoreError::Failed(_))));
        assert_eq!(vault.state, VaultState::Locked);
    }
}
