//! Where a project's database is and how to log in to it.

use super::driver::DatabaseDriverType;

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ConnectionInfo {
    pub host: String,
    pub port: u16,
    pub username: String,
    /// Plaintext password for the current session only. Set for a
    /// connection that was just entered (e.g. the create-project form) and
    /// not yet moved into the OS credential store. A project loaded fresh
    /// from disk starts with this empty and falls back to `credential_id`
    /// in [`Self::resolve_password`].
    ///
    /// Serializing this struct (see the manual `Serialize` impl below)
    /// omits this field whenever `credential_id` is set — i.e. whenever the
    /// password has successfully made it into the credential store. If it
    /// hasn't (no usable keychain/Secret Service on this machine), the
    /// password is written here as a fallback rather than losing it; see
    /// [`Self::ensure_credential_stored`].
    #[serde(default)]
    pub password: String,
    /// Identifier for this connection's password in the OS credential
    /// store (see `secrets`). Empty when no password has been
    /// stored there — either a fresh connection not yet persisted, or one
    /// whose credential-store save failed.
    #[serde(default)]
    pub credential_id: String,
    #[serde(default)]
    pub database: String,
}

impl serde::Serialize for ConnectionInfo {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;

        let include_password = self.credential_id.is_empty();
        let field_count = 4 + usize::from(include_password);
        let mut state = serializer.serialize_struct("ConnectionInfo", field_count)?;
        state.serialize_field("host", &self.host)?;
        state.serialize_field("port", &self.port)?;
        state.serialize_field("username", &self.username)?;
        if include_password {
            state.serialize_field("password", &self.password)?;
        }
        state.serialize_field("credential_id", &self.credential_id)?;
        state.serialize_field("database", &self.database)?;
        state.end()
    }
}

impl ConnectionInfo {
    /// Moves the in-memory password into the OS credential store if it
    /// hasn't been already, so an upcoming save doesn't have to choose
    /// between losing the password and writing it to disk in plaintext.
    /// A failed attempt (no usable credential store) is logged and the
    /// password is left in place — the next save will fall back to
    /// writing it inline (see the `Serialize` impl above) rather than
    /// losing it, and this is retried on every save.
    pub(crate) fn ensure_credential_stored(&mut self, credential_id_hint: &str) {
        if self.password.is_empty() || !self.credential_id.is_empty() {
            return;
        }
        match crate::secrets::save_credential(credential_id_hint, &self.password) {
            Ok(()) => self.credential_id = credential_id_hint.to_string(),
            Err(error) => {
                eprintln!(
                    "kade: failed to save credential for project {credential_id_hint}: {error}"
                );
            }
        }
    }

    /// The in-memory password if one is set, otherwise the credential
    /// store's entry for `credential_id`. Returns an empty string if
    /// neither is available (e.g. a legacy project with no credential and
    /// no password present either).
    pub fn resolve_password(&self) -> Result<String, sqlx::Error> {
        if !self.password.is_empty() {
            return Ok(self.password.clone());
        }
        if self.credential_id.is_empty() {
            return Ok(String::new());
        }
        crate::secrets::load_credential(&self.credential_id)
            .map_err(|error| sqlx::Error::Configuration(Box::new(error)))
    }

    pub fn connection_string(&self, driver: DatabaseDriverType) -> Result<String, sqlx::Error> {
        let mut url = url::Url::parse(&format!("{}://localhost", driver.scheme()))
            .map_err(|error| sqlx::Error::Configuration(Box::new(error)))?;
        url.set_host(Some(&self.host))
            .map_err(|error| sqlx::Error::Configuration(Box::new(error)))?;
        url.set_port(Some(self.port))
            .map_err(|()| sqlx::Error::InvalidArgument("invalid database port".to_string()))?;
        url.set_username(&self.username)
            .map_err(|()| sqlx::Error::InvalidArgument("invalid database username".to_string()))?;
        url.set_password(Some(&self.resolve_password()?))
            .map_err(|()| sqlx::Error::InvalidArgument("invalid database password".to_string()))?;
        if !self.database.is_empty() {
            url.set_path(&format!("/{}", self.database));
        }

        Ok(url.to_string())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn info(password: &str, credential_id: &str, database: &str) -> ConnectionInfo {
        ConnectionInfo {
            host: "localhost".to_string(),
            port: 5432,
            username: "postgres".to_string(),
            password: password.to_string(),
            credential_id: credential_id.to_string(),
            database: database.to_string(),
        }
    }

    #[test]
    fn connection_string_includes_database_path_when_set() {
        let info = ConnectionInfo {
            host: "localhost".to_string(),
            port: 5432,
            username: "postgres".to_string(),
            password: "password".to_string(),
            credential_id: String::new(),
            database: "orders_db".to_string(),
        };

        let connection_string = info
            .connection_string(DatabaseDriverType::Postgres)
            .unwrap();
        assert!(connection_string.ends_with("/orders_db"));
    }

    #[test]
    fn connection_string_omits_path_when_database_empty() {
        let info = ConnectionInfo {
            host: "localhost".to_string(),
            port: 5432,
            username: "postgres".to_string(),
            password: "password".to_string(),
            credential_id: String::new(),
            database: String::new(),
        };

        let connection_string = info
            .connection_string(DatabaseDriverType::Postgres)
            .unwrap();
        assert!(connection_string.ends_with(":5432"));
    }

    #[test]
    fn password_is_never_serialized_but_credential_id_is() {
        let info = ConnectionInfo {
            host: "localhost".to_string(),
            port: 5432,
            username: "postgres".to_string(),
            password: "s3cret".to_string(),
            credential_id: "project-1".to_string(),
            database: String::new(),
        };

        let json = serde_json::to_string(&info).unwrap();
        assert!(!json.contains("s3cret"));
        assert!(!json.contains("\"password\""));
        assert!(json.contains("\"credential_id\":\"project-1\""));
    }

    #[test]
    fn resolve_password_prefers_in_memory_password_over_credential_store() {
        let info = ConnectionInfo {
            host: "localhost".to_string(),
            port: 5432,
            username: "postgres".to_string(),
            password: "in-memory".to_string(),
            credential_id: "does-not-matter-here".to_string(),
            database: String::new(),
        };

        assert_eq!(info.resolve_password().unwrap(), "in-memory");
    }

    #[test]
    fn resolve_password_is_empty_with_neither_password_nor_credential_id() {
        let info = ConnectionInfo {
            host: "localhost".to_string(),
            port: 5432,
            username: "postgres".to_string(),
            password: String::new(),
            credential_id: String::new(),
            database: String::new(),
        };

        assert_eq!(info.resolve_password().unwrap(), "");
    }

    #[test]
    fn a_password_without_a_credential_is_written_inline() {
        let json = serde_json::to_string(&info("pw", "", "")).unwrap();
        assert!(json.contains("\"password\":\"pw\""));
        let back: ConnectionInfo = serde_json::from_str(&json).unwrap();
        assert_eq!(back, info("pw", "", ""));
    }

    #[test]
    fn an_old_file_without_credential_fields_still_loads() {
        let json = r#"{"host":"h","port":1,"username":"u","password":"p"}"#;
        let loaded: ConnectionInfo = serde_json::from_str(json).unwrap();
        assert_eq!(loaded.credential_id, "");
        assert_eq!(loaded.database, "");
        assert_eq!(loaded.password, "p");
    }

    #[test]
    fn storing_the_credential_moves_the_password_into_the_vault() {
        let mut stored = info("vaulted", "", "");
        stored.ensure_credential_stored("connection-test-store");
        assert_eq!(stored.credential_id, "connection-test-store");
        assert_eq!(stored.resolve_password().unwrap(), "vaulted");
        stored.password.clear();
        assert_eq!(stored.resolve_password().unwrap(), "vaulted");
        let _ = crate::secrets::delete_credential("connection-test-store");
    }

    #[test]
    fn storing_is_skipped_without_a_password_or_when_already_stored() {
        let mut empty = info("", "", "");
        empty.ensure_credential_stored("connection-test-skip");
        assert_eq!(empty.credential_id, "");

        let mut already = info("pw", "existing", "");
        already.ensure_credential_stored("connection-test-other");
        assert_eq!(already.credential_id, "existing");
    }

    #[test]
    fn a_missing_vault_entry_fails_to_resolve() {
        assert!(info("", "connection-test-missing", "")
            .resolve_password()
            .is_err());
    }

    #[test]
    fn special_characters_in_credentials_are_escaped_in_the_url() {
        let mut special = info("p@ss/word", "", "my db");
        special.username = "us er".to_string();
        let url = special
            .connection_string(DatabaseDriverType::Postgres)
            .unwrap();
        assert!(url.starts_with("postgres://us%20er:p%40ss%2Fword@localhost:5432/"));
    }
}
