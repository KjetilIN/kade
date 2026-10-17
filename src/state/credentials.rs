//! Wraps the OS-native credential store (macOS Keychain, Windows Credential
//! Manager, Linux Secret Service) via the `keyring` crate, so database
//! passwords never need to live in `~/.kade/projects/*/project.json`.
//!
//! Every error from the `keyring` crate is turned into a plain `String`
//! before it leaves this module. The crate's errors never carry the secret
//! value itself, but funneling them through one place here means callers
//! can safely log or display the message without needing to remember that
//! rule themselves.
//!
//! Under `cfg(test)`, `save_credential`/`load_credential`/`delete_credential`
//! are backed by an in-process fake instead of the real `keyring` crate.
//! `ProjectStateManager::save_to`/`migrate_legacy` call into this module for
//! every project that still has an in-memory password, so without this swap
//! plain `cargo test` runs would hit the real OS credential store — on
//! macOS that can mean a blocking "kade wants to use your confidential
//! information" Keychain prompt with no one there to click Allow, and on
//! any platform it would leave real, never-cleaned-up entries behind from
//! test runs. [`tests::round_trip_save_load_delete`] below exercises the
//! real backend directly (bypassing this swap) to verify it still works.

#[cfg(not(test))]
use keyring::Entry;

/// Credential-store "service" name grouping every entry this app creates.
const SERVICE: &str = "kade";

/// Overrides [`SERVICE`] — the e2e suite sets it so its runs never read or
/// write the entries of a real install on the same machine.
#[cfg_attr(test, allow(dead_code))]
const SERVICE_ENV_VAR: &str = "KADE_CREDENTIAL_SERVICE";

/// The service name to use, given the override variable's value.
fn resolve_service(override_value: Option<String>) -> String {
    override_value
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| SERVICE.to_string())
}

#[cfg(not(test))]
fn entry(credential_id: &str) -> Result<Entry, String> {
    let service = resolve_service(std::env::var(SERVICE_ENV_VAR).ok());
    Entry::new(&service, credential_id)
        .map_err(|e| format!("could not access the system credential store: {e}"))
}

/// Stores `password` under `credential_id` in the OS credential store,
/// overwriting any existing value for that id.
pub fn save_credential(credential_id: &str, password: &str) -> Result<(), String> {
    #[cfg(test)]
    {
        fake_store::save(credential_id, password)
    }
    #[cfg(not(test))]
    {
        entry(credential_id)?
            .set_password(password)
            .map_err(|e| format!("could not save credential: {e}"))
    }
}

/// Reads back the password stored under `credential_id`.
pub fn load_credential(credential_id: &str) -> Result<String, String> {
    #[cfg(test)]
    {
        fake_store::load(credential_id)
    }
    #[cfg(not(test))]
    {
        entry(credential_id)?
            .get_password()
            .map_err(|e| format!("could not load credential: {e}"))
    }
}

/// Removes the password stored under `credential_id`, if any. A missing
/// entry is not treated as an error: either way there is nothing left for
/// this id in the credential store afterward.
///
/// Project deletion (#9) doesn't call this yet; once it does, a removed
/// project won't leave an orphaned credential behind.
// In a cfg(test) build this function's body is the trivial fake-store arm,
// which always returns Ok — clippy sees only that arm and (correctly, for
// that one config) calls the Result wrapper unnecessary. The real
// (non-test) arm can fail, so the shared `Result` signature is deliberate.
#[cfg_attr(test, allow(clippy::unnecessary_wraps))]
pub fn delete_credential(credential_id: &str) -> Result<(), String> {
    #[cfg(test)]
    {
        fake_store::delete(credential_id);
        Ok(())
    }
    #[cfg(not(test))]
    {
        match entry(credential_id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("could not delete credential: {e}")),
        }
    }
}

/// In-process, per-test-binary-run stand-in for the OS credential store.
/// See the module doc for why `cargo test` must never reach the real one.
#[cfg(test)]
mod fake_store {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

    fn store() -> &'static Mutex<HashMap<String, String>> {
        static STORE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
        STORE.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn lock(
        store: &'static Mutex<HashMap<String, String>>,
    ) -> std::sync::MutexGuard<'static, HashMap<String, String>> {
        store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    // Mirrors the real store's fallible signature (see module doc) even
    // though this fake can't actually fail.
    #[allow(clippy::unnecessary_wraps)]
    pub fn save(id: &str, password: &str) -> Result<(), String> {
        lock(store()).insert(id.to_string(), password.to_string());
        Ok(())
    }

    pub fn load(id: &str) -> Result<String, String> {
        lock(store())
            .get(id)
            .cloned()
            .ok_or_else(|| "no entry found for this id".to_string())
    }

    pub fn delete(id: &str) {
        lock(store()).remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_load_delete_round_trip_against_the_fake_store() {
        let id = "fake-store-round-trip";

        save_credential(id, "s3cret").expect("save should succeed");
        assert_eq!(load_credential(id).as_deref(), Ok("s3cret"));

        delete_credential(id).expect("delete should succeed");
        assert!(load_credential(id).is_err());

        // Deleting again is a no-op, not an error.
        delete_credential(id).expect("deleting a missing entry is not an error");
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
