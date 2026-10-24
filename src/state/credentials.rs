//! Database passwords and provider API keys, kept in the OS-native
//! credential store (macOS Keychain, Windows Credential Manager, Linux
//! Secret Service) via the `keyring` crate.
//!
//! Every secret lives in **one** store entry, the vault (service `kade`,
//! account `vault`), as a JSON map from credential id to secret. It's read
//! once, when the user unlocks kade at launch (see `unlock`), and served
//! from memory after that, so the system asks at most once per launch
//! instead of once per secret, and nothing reads the store on the UI
//! thread. Saving or deleting a secret writes the whole entry back.
//!
//! Before the vault, each secret was its own entry under its credential id.
//! The first unlock moves those into the vault and deletes them.
//!
//! Every error is turned into a plain `String` (or [`StoreError`]) before
//! it leaves this module. The `keyring` crate's errors never carry the
//! secret itself, and funneling them through here keeps it that way.
//!
//! Under `cfg(test)` the vault starts unlocked over an in-memory store, so
//! `cargo test` never reaches the real OS store: on macOS that could mean a
//! blocking Keychain prompt with no one there to answer it, and on any
//! platform it would leave entries behind.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

/// Credential-store "service" name grouping every entry this app creates.
const SERVICE: &str = "kade";

/// Overrides [`SERVICE`] — the e2e suite sets it so its runs never read or
/// write the entries of a real install on the same machine.
#[cfg_attr(test, allow(dead_code))]
const SERVICE_ENV_VAR: &str = "KADE_CREDENTIAL_SERVICE";

/// The one entry holding every secret.
const VAULT_ACCOUNT: &str = "vault";

/// The service name to use, given the override variable's value.
fn resolve_service(override_value: Option<String>) -> String {
    override_value
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| SERVICE.to_string())
}

/// Why the credential store couldn't be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// There's no usable store on this machine (e.g. no Secret Service).
    Unavailable(String),
    /// The store is there but the call failed, e.g. access was denied.
    Failed(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(reason) => write!(f, "no system credential store: {reason}"),
            Self::Failed(reason) => write!(f, "the system credential store failed: {reason}"),
        }
    }
}

/// Raw entries in a credential store, by account name.
trait Store: Send {
    fn get(&self, account: &str) -> Result<Option<String>, StoreError>;
    fn set(&self, account: &str, value: &str) -> Result<(), StoreError>;
    fn delete(&self, account: &str) -> Result<(), StoreError>;
}

#[cfg(not(test))]
struct KeyringStore {
    service: String,
}

#[cfg(not(test))]
impl KeyringStore {
    fn entry(&self, account: &str) -> Result<keyring::Entry, StoreError> {
        keyring::Entry::new(&self.service, account).map_err(|e| classify(&e))
    }
}

#[cfg(not(test))]
fn classify(error: &keyring::Error) -> StoreError {
    match error {
        keyring::Error::NoStorageAccess(_) | keyring::Error::NoDefaultStore => {
            StoreError::Unavailable(error.to_string())
        }
        _ => StoreError::Failed(error.to_string()),
    }
}

#[cfg(not(test))]
impl Store for KeyringStore {
    fn get(&self, account: &str) -> Result<Option<String>, StoreError> {
        match self.entry(account)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(classify(&error)),
        }
    }

    fn set(&self, account: &str, value: &str) -> Result<(), StoreError> {
        self.entry(account)?
            .set_password(value)
            .map_err(|e| classify(&e))
    }

    fn delete(&self, account: &str) -> Result<(), StoreError> {
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(classify(&error)),
        }
    }
}

/// The vault entry as stored.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct VaultFile {
    version: u32,
    secrets: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum VaultState {
    /// Not read yet: secrets can't be loaded or saved.
    Locked,
    Unlocked(BTreeMap<String, String>),
    /// There's no store: nothing is loaded, and saves fail so callers fall
    /// back to keeping the secret elsewhere (see `ConnectionInfo`).
    Unavailable,
}

/// What an unlock did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnlockOutcome {
    /// Secrets moved from their old separate entries into the vault.
    pub migrated: usize,
    /// Old entries that exist but couldn't be read; those secrets need
    /// entering again.
    pub unreadable: Vec<String>,
}

struct Vault {
    store: Box<dyn Store>,
    state: VaultState,
}

impl Vault {
    fn new(store: Box<dyn Store>) -> Self {
        Self {
            store,
            state: VaultState::Locked,
        }
    }

    /// Reads the vault entry once. Without one, moves the secrets saved
    /// under `legacy_ids` (one entry each, before the vault) into a new
    /// vault and deletes those entries.
    fn unlock(&mut self, legacy_ids: &[String]) -> Result<UnlockOutcome, StoreError> {
        let saved = match self.store.get(VAULT_ACCOUNT) {
            Ok(saved) => saved,
            Err(error) => {
                if matches!(error, StoreError::Unavailable(_)) {
                    self.state = VaultState::Unavailable;
                }
                return Err(error);
            }
        };
        if let Some(json) = saved {
            let file: VaultFile = serde_json::from_str(&json).map_err(|e| {
                StoreError::Failed(format!("the saved secrets couldn't be read: {e}"))
            })?;
            self.state = VaultState::Unlocked(file.secrets);
            return Ok(UnlockOutcome::default());
        }

        let mut secrets = BTreeMap::new();
        let mut outcome = UnlockOutcome::default();
        for id in legacy_ids {
            match self.store.get(id) {
                Ok(Some(secret)) => {
                    secrets.insert(id.clone(), secret);
                }
                Ok(None) => {}
                Err(_) => outcome.unreadable.push(id.clone()),
            }
        }
        self.write(&secrets)?;
        for id in secrets.keys() {
            // Best effort: a leftover entry is harmless once the vault has it.
            let _ = self.store.delete(id);
        }
        outcome.migrated = secrets.len();
        self.state = VaultState::Unlocked(secrets);
        Ok(outcome)
    }

    fn load(&self, id: &str) -> Result<String, String> {
        match &self.state {
            VaultState::Unlocked(secrets) => secrets
                .get(id)
                .cloned()
                .ok_or_else(|| "no saved secret for this id".to_string()),
            VaultState::Locked => Err("kade is locked".to_string()),
            VaultState::Unavailable => Err("no system credential store is available".to_string()),
        }
    }

    fn save(&mut self, id: &str, secret: &str) -> Result<(), String> {
        let VaultState::Unlocked(secrets) = &self.state else {
            return Err(self.load(id).err().unwrap_or_default());
        };
        let mut next = secrets.clone();
        next.insert(id.to_string(), secret.to_string());
        self.write(&next).map_err(|e| e.to_string())?;
        self.state = VaultState::Unlocked(next);
        Ok(())
    }

    fn delete(&mut self, id: &str) -> Result<(), String> {
        let VaultState::Unlocked(secrets) = &self.state else {
            return Err(self.load(id).err().unwrap_or_default());
        };
        if !secrets.contains_key(id) {
            return Ok(());
        }
        let mut next = secrets.clone();
        next.remove(id);
        self.write(&next).map_err(|e| e.to_string())?;
        self.state = VaultState::Unlocked(next);
        Ok(())
    }

    fn write(&self, secrets: &BTreeMap<String, String>) -> Result<(), StoreError> {
        let file = VaultFile {
            version: 1,
            secrets: secrets.clone(),
        };
        let json = serde_json::to_string(&file)
            .map_err(|e| StoreError::Failed(format!("couldn't encode the secrets: {e}")))?;
        self.store.set(VAULT_ACCOUNT, &json)
    }
}

fn vault() -> MutexGuard<'static, Vault> {
    static VAULT: OnceLock<Mutex<Vault>> = OnceLock::new();
    VAULT
        .get_or_init(|| Mutex::new(initial_vault()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

#[cfg(not(test))]
fn initial_vault() -> Vault {
    Vault::new(Box::new(KeyringStore {
        service: resolve_service(std::env::var(SERVICE_ENV_VAR).ok()),
    }))
}

#[cfg(test)]
fn initial_vault() -> Vault {
    let mut vault = Vault::new(Box::new(memory::MemoryStore::default()));
    vault.state = VaultState::Unlocked(BTreeMap::new());
    vault
}

/// Reads the vault from the credential store, once per launch. Blocking:
/// the system may ask the user to allow access, so call it off the UI
/// thread. `legacy_ids` are the credential ids that may still have their
/// own entries from before the vault.
pub fn unlock(legacy_ids: &[String]) -> Result<UnlockOutcome, StoreError> {
    vault().unlock(legacy_ids)
}

/// Stores `secret` under `credential_id`, overwriting any existing value.
/// Fails while kade is locked or there's no credential store.
pub fn save_credential(credential_id: &str, secret: &str) -> Result<(), String> {
    vault().save(credential_id, secret)
}

/// The secret stored under `credential_id`.
pub fn load_credential(credential_id: &str) -> Result<String, String> {
    vault().load(credential_id)
}

/// Removes the secret stored under `credential_id`, if any. A missing one
/// is not an error.
///
/// Project deletion (#9) doesn't call this yet; once it does, a removed
/// project won't leave an orphaned secret behind.
pub fn delete_credential(credential_id: &str) -> Result<(), String> {
    vault().delete(credential_id)
}

/// An in-memory credential store for tests, which can be told to fail.
#[cfg(test)]
mod memory {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};

    use super::{Store, StoreError};

    #[derive(Default, Clone)]
    pub struct MemoryStore {
        pub entries: Arc<Mutex<HashMap<String, String>>>,
        pub writes: Arc<AtomicUsize>,
        /// Every call fails with this.
        pub fail: Option<StoreError>,
        /// Reads of these accounts fail.
        pub unreadable: Vec<String>,
    }

    impl MemoryStore {
        pub fn with(entries: &[(&str, &str)]) -> Self {
            let store = Self::default();
            store
                .entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(
                    entries
                        .iter()
                        .map(|(k, v)| ((*k).to_string(), (*v).to_string())),
                );
            store
        }

        pub fn get_raw(&self, account: &str) -> Option<String> {
            self.entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(account)
                .cloned()
        }

        pub fn writes(&self) -> usize {
            self.writes.load(Ordering::SeqCst)
        }

        fn check(&self) -> Result<(), StoreError> {
            self.fail.clone().map_or(Ok(()), Err)
        }
    }

    impl Store for MemoryStore {
        fn get(&self, account: &str) -> Result<Option<String>, StoreError> {
            self.check()?;
            if self.unreadable.iter().any(|a| a == account) {
                return Err(StoreError::Failed("access denied".into()));
            }
            Ok(self.get_raw(account))
        }

        fn set(&self, account: &str, value: &str) -> Result<(), StoreError> {
            self.check()?;
            self.writes.fetch_add(1, Ordering::SeqCst);
            self.entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(account.to_string(), value.to_string());
            Ok(())
        }

        fn delete(&self, account: &str) -> Result<(), StoreError> {
            self.check()?;
            self.entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(account);
            Ok(())
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::memory::MemoryStore;
    use super::*;

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| (*id).to_string()).collect()
    }

    #[test]
    fn save_load_delete_round_trip_through_the_global_vault() {
        let id = "global-vault-round-trip";
        save_credential(id, "s3cret").unwrap();
        assert_eq!(load_credential(id).as_deref(), Ok("s3cret"));
        delete_credential(id).unwrap();
        assert!(load_credential(id).is_err());
        delete_credential(id).expect("deleting a missing secret is not an error");
    }

    #[test]
    fn a_locked_vault_neither_loads_nor_saves() {
        let mut vault = Vault::new(Box::new(MemoryStore::default()));
        assert_eq!(vault.load("x"), Err("kade is locked".to_string()));
        assert!(vault.save("x", "y").is_err());
        assert!(vault.delete("x").is_err());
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
        assert!(
            vault.save("x", "y").is_err(),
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

    #[test]
    fn service_name_defaults_to_kade() {
        assert_eq!(resolve_service(None), "kade");
        assert_eq!(resolve_service(Some(String::new())), "kade");
    }

    #[test]
    fn service_name_can_be_overridden() {
        assert_eq!(resolve_service(Some("kade-e2e".into())), "kade-e2e");
    }

    // Touches the real OS credential store directly (bypassing the fake
    // backend the module itself uses under cfg(test) — see the module doc)
    // — there is no portable mock for the `keyring` crate's convenience
    // API, and a headless CI runner isn't guaranteed to have one available
    // (e.g. no Secret Service daemon). Run manually with
    // `cargo test -- --ignored` on a machine with a working
    // keychain/Secret Service to verify the round trip.
    #[test]
    #[ignore = "touches the real OS credential store"]
    #[allow(clippy::unwrap_used)]
    fn round_trip_save_load_delete() {
        use keyring::Entry;

        let id = format!("kade-credentials-test-{}", std::process::id());
        let entry = Entry::new("kade", &id).unwrap();

        entry.set_password("s3cret").unwrap();
        assert_eq!(entry.get_password().unwrap(), "s3cret");

        entry.delete_credential().unwrap();
        assert!(entry.get_password().is_err());
    }
}
