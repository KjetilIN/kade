//! Raw entries in the OS credential store, behind a trait so tests can use
//! an in-memory store instead.

/// Credential-store "service" name grouping every entry this app creates.
const SERVICE: &str = "kade";

/// Overrides [`SERVICE`] — the e2e suite sets it so its runs never read or
/// write the entries of a real install on the same machine.
#[cfg_attr(test, allow(dead_code))]
pub const SERVICE_ENV_VAR: &str = "KADE_CREDENTIAL_SERVICE";

/// The service name to use, given the override variable's value.
pub fn resolve_service(override_value: Option<String>) -> String {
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

impl std::error::Error for StoreError {}

/// Raw entries in a credential store, by account name.
pub trait Store: Send {
    fn get(&self, account: &str) -> Result<Option<String>, StoreError>;
    fn set(&self, account: &str, value: &str) -> Result<(), StoreError>;
    fn delete(&self, account: &str) -> Result<(), StoreError>;
}

/// The OS store, via the `keyring` crate.
#[cfg(not(test))]
pub struct KeyringStore {
    pub service: String,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_name_defaults_to_kade() {
        assert_eq!(resolve_service(None), "kade");
        assert_eq!(resolve_service(Some(String::new())), "kade");
    }

    #[test]
    fn service_name_can_be_overridden() {
        assert_eq!(resolve_service(Some("kade-e2e".into())), "kade-e2e");
    }

    #[test]
    fn store_errors_say_which_kind_of_failure() {
        assert_eq!(
            StoreError::Unavailable("no daemon".into()).to_string(),
            "no system credential store: no daemon"
        );
        assert_eq!(
            StoreError::Failed("denied".into()).to_string(),
            "the system credential store failed: denied"
        );
    }

    // Touches the real OS credential store directly (bypassing the fake
    // backend the vault uses under cfg(test) — see `secrets`) — there is no
    // portable mock for the `keyring` crate's convenience API, and a
    // headless CI runner isn't guaranteed to have one available (e.g. no
    // Secret Service daemon). Run manually with `cargo test -- --ignored`
    // on a machine with a working keychain/Secret Service to verify the
    // round trip.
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
