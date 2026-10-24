use sqlx::PgPool;
use std::time::Duration;
use strum::EnumString;
use strum::IntoStaticStr;
use strum::VariantArray;

/// A query either fails outright (`Sql`) or is cancelled for running longer
/// than the configured timeout (`Timeout`) — kept distinct so the UI can
/// show a clearly different message for the latter (#91).
#[derive(Debug)]
pub enum QueryError {
    Sql(sqlx::Error),
    Timeout { secs: u64 },
}

impl std::fmt::Display for QueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sql(error) => write!(f, "{error}"),
            Self::Timeout { secs } => write!(f, "query timed out after {secs}s"),
        }
    }
}

impl std::error::Error for QueryError {}

/// Races `future` against `duration`, mapping a successful completion's own
/// error through `QueryError::Sql` and an elapsed deadline to
/// `QueryError::Timeout`. Split out from `SqlDriver::query` so the
/// cancel/report behavior is testable without a live database connection.
async fn with_timeout<T>(
    duration: Duration,
    future: impl std::future::Future<Output = Result<T, sqlx::Error>>,
) -> Result<T, QueryError> {
    match tokio::time::timeout(duration, future).await {
        Ok(result) => result.map_err(QueryError::Sql),
        Err(_elapsed) => Err(QueryError::Timeout {
            secs: duration.as_secs(),
        }),
    }
}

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
    /// store (see `state::credentials`). Empty when no password has been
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
        match crate::state::save_credential(credential_id_hint, &self.password) {
            Ok(()) => self.credential_id = credential_id_hint.to_string(),
            Err(message) => {
                eprintln!(
                    "kade: failed to save credential for project {credential_id_hint}: {message}"
                );
            }
        }
    }

    /// The in-memory password if one is set, otherwise the credential
    /// store's entry for `credential_id`. Returns an empty string if
    /// neither is available (e.g. a legacy project with no credential and
    /// no password present either).
    fn resolve_password(&self) -> Result<String, sqlx::Error> {
        if !self.password.is_empty() {
            return Ok(self.password.clone());
        }
        if self.credential_id.is_empty() {
            return Ok(String::new());
        }
        crate::state::load_credential(&self.credential_id)
            .map_err(|message| sqlx::Error::Configuration(Box::new(std::io::Error::other(message))))
    }

    fn connection_string(&self, driver: DatabaseDriverType) -> Result<String, sqlx::Error> {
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

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    VariantArray,
    IntoStaticStr,
    EnumString,
)]
#[strum(ascii_case_insensitive)]
pub enum DatabaseDriverType {
    #[default]
    #[strum(serialize = "PostGres")]
    Postgres,
}

impl DatabaseDriverType {
    pub const ALL: &'static [Self] = Self::VARIANTS;

    pub fn as_str(self) -> &'static str {
        self.into()
    }

    const fn scheme(self) -> &'static str {
        match self {
            Self::Postgres => "postgres",
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SqlDriver {
    #[serde(skip)]
    connection_pool: Option<PgPool>,
    driver_type: DatabaseDriverType,
    connection_info: ConnectionInfo,
}

impl PartialEq for SqlDriver {
    fn eq(&self, other: &Self) -> bool {
        self.driver_type == other.driver_type && self.connection_info == other.connection_info
    }
}

impl SqlDriver {
    pub async fn new(
        driver_type: DatabaseDriverType,
        connection_info: ConnectionInfo,
    ) -> Result<Self, sqlx::Error> {
        let mut driver = Self {
            connection_pool: None,
            driver_type,
            connection_info,
        };
        driver.connect().await?;
        Ok(driver)
    }

    /// A driver that has never connected, for unit tests of code that holds
    /// a driver but must not reach a database.
    #[cfg(test)]
    pub(crate) fn disconnected() -> Self {
        Self {
            connection_pool: None,
            driver_type: DatabaseDriverType::Postgres,
            connection_info: ConnectionInfo {
                host: "localhost".to_string(),
                port: 5432,
                username: "test".to_string(),
                password: String::new(),
                credential_id: String::new(),
                database: "test".to_string(),
            },
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connection_pool
            .as_ref()
            .is_some_and(|pool| !pool.is_closed())
    }

    pub fn database_name(&self) -> &str {
        &self.connection_info.database
    }

    /// Where this connection's password is kept in the credential vault;
    /// empty when it isn't there.
    pub fn credential_id(&self) -> &str {
        &self.connection_info.credential_id
    }

    /// The connected role's username — surfaced in a permission-denied
    /// error's detail line ("Connected as `<username>` — this role may not
    /// have ... ").
    pub fn username(&self) -> &str {
        &self.connection_info.username
    }

    /// See [`ConnectionInfo::ensure_credential_stored`].
    pub(crate) fn ensure_credential_stored(&mut self, credential_id_hint: &str) {
        self.connection_info
            .ensure_credential_stored(credential_id_hint);
    }

    pub async fn connect(&mut self) -> Result<(), sqlx::Error> {
        if self.is_connected() {
            return Ok(());
        }

        let connection_string = self.connection_info.connection_string(self.driver_type)?;
        self.connection_pool = Some(PgPool::connect(&connection_string).await?);
        Ok(())
    }

    /// Executes `statement` exactly as the user typed it (see
    /// [`user_statement`]).
    pub async fn query(
        &mut self,
        statement: &str,
        timeout: Duration,
    ) -> Result<Vec<sqlx::postgres::PgRow>, QueryError> {
        self.connect().await.map_err(QueryError::Sql)?;
        let pool = self
            .connection_pool
            .as_ref()
            .ok_or(sqlx::Error::PoolClosed)
            .map_err(QueryError::Sql)?;

        with_timeout(timeout, user_statement(statement).fetch_all(pool)).await
    }

    /// Like [`Self::query`], but inside a `READ ONLY` transaction that is
    /// always rolled back, so Postgres itself rejects any write — the agent's
    /// read-only guarantee doesn't rest on classifying the SQL correctly.
    pub async fn query_read_only(
        &mut self,
        statement: &str,
        timeout: Duration,
    ) -> Result<Vec<sqlx::postgres::PgRow>, QueryError> {
        self.connect().await.map_err(QueryError::Sql)?;
        let pool = self
            .connection_pool
            .as_ref()
            .ok_or(sqlx::Error::PoolClosed)
            .map_err(QueryError::Sql)?;

        with_timeout(timeout, async {
            let mut transaction = pool.begin().await?;
            sqlx::query("SET TRANSACTION READ ONLY")
                .execute(&mut *transaction)
                .await?;
            let rows = user_statement(statement)
                .fetch_all(&mut *transaction)
                .await?;
            transaction.rollback().await?;
            Ok(rows)
        })
        .await
    }

    pub async fn fetch_schema(&mut self) -> Result<super::schema::SchemaSnapshot, sqlx::Error> {
        self.connect().await?;
        let pool = self
            .connection_pool
            .as_ref()
            .ok_or(sqlx::Error::PoolClosed)?;
        super::schema::fetch_schema(pool).await
    }
}

/// Wraps user-authored SQL for execution. This is the one deliberate
/// exception to parameter binding in this codebase: running arbitrary
/// user-authored SQL *is* the product, so there's no fixed query shape to
/// bind values into — `AssertSqlSafe` is sqlx's explicit opt-out for that
/// case. Any SQL the *app itself* constructs (e.g.
/// `schema::fetch_schema`'s `information_schema` query) must still use
/// sqlx's bound-parameter APIs for any value it splices in, rather than
/// formatting/concatenating a query string — see #89.
fn user_statement(
    statement: &str,
) -> sqlx::query::Query<'static, sqlx::Postgres, sqlx::postgres::PgArguments> {
    sqlx::query(sqlx::AssertSqlSafe(statement.to_owned()))
}

/// Counts occurrences of `needle` across every `.rs` file under `src/`.
/// Used by the #89 regression test below; not a general-purpose helper.
#[cfg(test)]
fn count_occurrences_in_src(needle: &str) -> usize {
    fn walk(dir: &std::path::Path, needle: &str) -> usize {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        entries
            .flatten()
            .map(|entry| {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, needle)
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    std::fs::read_to_string(&path)
                        .map_or(0, |contents| contents.matches(needle).count())
                } else {
                    0
                }
            })
            .sum()
    }
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        needle,
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    // Regression guard for #89: `AssertSqlSafe` is the deliberate escape
    // hatch for the user's own free-form SQL (see `query`'s doc comment).
    // If this count ever grows, the new call site needs the same audit —
    // either it's also the user's raw text, or it's app-constructed SQL
    // that should use sqlx's bound-parameter APIs instead of this.
    #[test]
    fn assert_sql_safe_is_used_exactly_once_for_the_users_own_query() {
        // Built via concat! rather than written as one literal, so this
        // test's own source doesn't match the pattern it's searching for.
        let needle = concat!("sqlx::", "AssertSqlSafe(");
        assert_eq!(count_occurrences_in_src(needle), 1);
    }

    #[test]
    fn scheme_returns_postgres_for_postgres_variant() {
        assert_eq!(DatabaseDriverType::Postgres.scheme(), "postgres");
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
    fn as_str_returns_postgres_label() {
        // `#[strum(serialize = "PostGres")]` drives `IntoStaticStr`,
        // which `as_str` delegates to.
        assert_eq!(DatabaseDriverType::Postgres.as_str(), "PostGres");
    }

    #[test]
    fn every_variant_has_scheme_and_str() {
        // Guards exhaustiveness: if a variant is added without a scheme
        // mapping, `scheme` won't compile; this additionally pins that
        // ALL is non-empty and every mapping is non-empty.
        assert!(!DatabaseDriverType::ALL.is_empty());
        for variant in DatabaseDriverType::ALL {
            assert!(!variant.scheme().is_empty());
            assert!(!variant.as_str().is_empty());
        }
    }

    #[test]
    fn all_matches_variants_in_declaration_order() {
        assert_eq!(DatabaseDriverType::ALL, &[DatabaseDriverType::Postgres]);
    }

    #[test]
    fn query_error_timeout_display_names_the_duration() {
        let error = QueryError::Timeout { secs: 30 };
        assert_eq!(error.to_string(), "query timed out after 30s");
    }

    #[tokio::test]
    async fn with_timeout_passes_through_a_fast_success() {
        let result = with_timeout(Duration::from_millis(50), async {
            Ok::<_, sqlx::Error>(42)
        })
        .await;
        assert!(matches!(result, Ok(42)));
    }

    #[tokio::test]
    async fn with_timeout_passes_through_a_fast_failure() {
        let result = with_timeout(Duration::from_millis(50), async {
            Err::<i32, _>(sqlx::Error::PoolClosed)
        })
        .await;
        assert!(matches!(
            result,
            Err(QueryError::Sql(sqlx::Error::PoolClosed))
        ));
    }

    #[tokio::test]
    async fn with_timeout_cancels_and_reports_a_slow_future() {
        let result = with_timeout(Duration::from_millis(10), async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            Ok::<_, sqlx::Error>(42)
        })
        .await;
        assert!(matches!(result, Err(QueryError::Timeout { .. })));
    }
}
