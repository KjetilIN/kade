//! Database passwords and provider API keys, kept in the OS-native
//! credential store (macOS Keychain, Windows Credential Manager, Linux
//! Secret Service) via the `keyring` crate.
//!
//! Every secret lives in **one** store entry, the vault (service `kade`,
//! account `vault`), as a JSON map from credential id to secret. It's read
//! once, when the user unlocks kade at launch (see [`unlock`]), and served
//! from memory after that, so the system asks at most once per launch
//! instead of once per secret, and nothing reads the store on the UI
//! thread. Saving or deleting a secret writes the whole entry back.
//!
//! Before the vault, each secret was its own entry under its credential id.
//! The first unlock moves those into the vault and deletes them.
//!
//! Errors leave this module as [`CredentialError`] or [`StoreError`]. The
//! `keyring` crate's errors never carry the secret itself, and funneling
//! them through here keeps it that way.
//!
//! Under `cfg(test)` the vault starts unlocked over an in-memory store, so
//! `cargo test` never reaches the real OS store: on macOS that could mean a
//! blocking Keychain prompt with no one there to answer it, and on any
//! platform it would leave entries behind.

pub mod auth;
#[cfg(test)]
mod memory;
mod store;
mod vault;

use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

pub use store::StoreError;
use vault::Vault;
pub use vault::{CredentialError, UnlockOutcome};

fn vault() -> MutexGuard<'static, Vault> {
    static VAULT: OnceLock<Mutex<Vault>> = OnceLock::new();
    VAULT
        .get_or_init(|| Mutex::new(initial_vault()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

#[cfg(not(test))]
fn initial_vault() -> Vault {
    Vault::new(Box::new(store::KeyringStore {
        service: store::resolve_service(std::env::var(store::SERVICE_ENV_VAR).ok()),
    }))
}

#[cfg(test)]
fn initial_vault() -> Vault {
    let mut vault = Vault::new(Box::new(memory::MemoryStore::default()));
    vault.state = vault::VaultState::Unlocked(std::collections::BTreeMap::new());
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
pub fn save_credential(credential_id: &str, secret: &str) -> Result<(), CredentialError> {
    vault().save(credential_id, secret)
}

/// The secret stored under `credential_id`.
pub fn load_credential(credential_id: &str) -> Result<String, CredentialError> {
    vault().load(credential_id)
}

/// Removes the secret stored under `credential_id`, if any. A missing one
/// is not an error.
///
/// Project deletion (#9) doesn't call this yet; once it does, a removed
/// project won't leave an orphaned secret behind.
pub fn delete_credential(credential_id: &str) -> Result<(), CredentialError> {
    vault().delete(credential_id)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn save_load_delete_round_trip_through_the_global_vault() {
        let id = "global-vault-round-trip";
        save_credential(id, "s3cret").unwrap();
        assert_eq!(load_credential(id).as_deref(), Ok("s3cret"));
        delete_credential(id).unwrap();
        assert_eq!(load_credential(id), Err(CredentialError::Missing));
        delete_credential(id).expect("deleting a missing secret is not an error");
    }
}
