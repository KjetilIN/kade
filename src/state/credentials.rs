//! Wraps the OS-native credential store (macOS Keychain, Windows Credential
//! Manager, Linux Secret Service) via the `keyring` crate, so database
//! passwords never need to live in `~/.kade/projects/*/project.json`.
//!
//! Every error from the `keyring` crate is turned into a plain `String`
//! before it leaves this module. The crate's errors never carry the secret
//! value itself, but funneling them through one place here means callers
//! can safely log or display the message without needing to remember that
//! rule themselves.

use keyring::Entry;

/// Credential-store "service" name grouping every entry this app creates.
const SERVICE: &str = "kade";

fn entry(credential_id: &str) -> Result<Entry, String> {
    Entry::new(SERVICE, credential_id)
        .map_err(|e| format!("could not access the system credential store: {e}"))
}

/// Stores `password` under `credential_id` in the OS credential store,
/// overwriting any existing value for that id.
pub fn save_credential(credential_id: &str, password: &str) -> Result<(), String> {
    entry(credential_id)?
        .set_password(password)
        .map_err(|e| format!("could not save credential: {e}"))
}

/// Reads back the password stored under `credential_id`.
pub fn load_credential(credential_id: &str) -> Result<String, String> {
    entry(credential_id)?
        .get_password()
        .map_err(|e| format!("could not load credential: {e}"))
}

/// Removes the password stored under `credential_id`, if any. A missing
/// entry is not treated as an error: either way there is nothing left for
/// this id in the credential store afterward.
///
/// Not yet called anywhere: once project deletion (#9) lands, its delete
/// flow should call this with the deleted project's `credential_id` so a
/// removed project doesn't leave an orphaned credential behind.
#[allow(dead_code)]
pub fn delete_credential(credential_id: &str) -> Result<(), String> {
    match entry(credential_id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("could not delete credential: {e}")),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    // Touches the real OS credential store — there is no portable mock for
    // the `keyring` crate's convenience API, and a headless CI runner isn't
    // guaranteed to have one available (e.g. no Secret Service daemon).
    // Run manually with `cargo test -- --ignored` on a machine with a
    // working keychain/Secret Service to verify the round trip.
    #[test]
    #[ignore = "touches the real OS credential store"]
    fn round_trip_save_load_delete() {
        let id = format!("kade-credentials-test-{}", std::process::id());

        save_credential(&id, "s3cret").unwrap();
        assert_eq!(load_credential(&id).unwrap(), "s3cret");

        delete_credential(&id).unwrap();
        assert!(load_credential(&id).is_err());

        // Deleting again is a no-op, not an error.
        delete_credential(&id).unwrap();
    }
}
