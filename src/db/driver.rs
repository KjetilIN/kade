//! The connection to a project's database, and running SQL on it.

use std::time::Duration;

use sqlx::{Column, Executor, PgPool, SqlSafeStr, SqlStr, Statement};
use strum::{EnumString, IntoStaticStr, VariantArray};

use super::connection::ConnectionInfo;
use super::error::QueryError;
use super::schema::{self, SchemaSnapshot};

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

    pub const fn scheme(self) -> &'static str {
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
        self.pool().await.map(|_| ())
    }

    /// The connection pool, connecting first if needed.
    async fn pool(&mut self) -> Result<&PgPool, sqlx::Error> {
        if !self.is_connected() {
            let connection_string = self.connection_info.connection_string(self.driver_type)?;
            self.connection_pool = Some(PgPool::connect(&connection_string).await?);
        }
        self.connection_pool.as_ref().ok_or(sqlx::Error::PoolClosed)
    }

    /// Executes `statement` exactly as the user typed it (see
    /// [`user_statement`]).
    pub async fn query(
        &mut self,
        statement: &str,
        timeout: Duration,
    ) -> Result<Vec<sqlx::postgres::PgRow>, QueryError> {
        let pool = self.pool().await.map_err(QueryError::Sql)?;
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
        let pool = self.pool().await.map_err(QueryError::Sql)?;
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

    /// Like [`Self::query_read_only`], but reads at most `max_rows` rows,
    /// through a cursor, so a huge result is never loaded whole. Also
    /// returns the statement's column names, which a result with no rows
    /// otherwise lacks. Runs only what a cursor can: a `SELECT`, `VALUES`
    /// or `TABLE`, possibly under `WITH`.
    pub async fn query_read_only_capped(
        &mut self,
        statement: &str,
        timeout: Duration,
        max_rows: usize,
    ) -> Result<(Vec<String>, Vec<sqlx::postgres::PgRow>), QueryError> {
        let pool = self.pool().await.map_err(QueryError::Sql)?;
        with_timeout(timeout, async {
            let mut transaction = pool.begin().await?;
            sqlx::query("SET TRANSACTION READ ONLY")
                .execute(&mut *transaction)
                .await?;
            let prepared = (&mut *transaction).prepare(user_sql(statement)).await?;
            let columns = prepared
                .columns()
                .iter()
                .map(|column| column.name().to_string())
                .collect();
            // Only the app's own text is added around the user's statement:
            // the cursor's fixed name and a row count.
            user_statement(&format!(
                "DECLARE kade_rows NO SCROLL CURSOR FOR {statement}"
            ))
            .execute(&mut *transaction)
            .await?;
            let rows = user_statement(&format!("FETCH FORWARD {} FROM kade_rows", max_rows.max(1)))
                .fetch_all(&mut *transaction)
                .await?;
            transaction.rollback().await?;
            Ok((columns, rows))
        })
        .await
    }

    pub async fn fetch_schema(&mut self) -> Result<SchemaSnapshot, sqlx::Error> {
        schema::fetch_schema(self.pool().await?).await
    }
}

/// Marks user-authored SQL as safe to run. This is the one deliberate
/// exception to parameter binding in this codebase: running arbitrary
/// user-authored SQL *is* the product, so there's no fixed query shape to
/// bind values into — `AssertSqlSafe` is sqlx's explicit opt-out for that
/// case. Any SQL the *app itself* constructs (e.g.
/// `schema::fetch_schema`'s `information_schema` query) must still use
/// sqlx's bound-parameter APIs for any value it splices in, rather than
/// formatting/concatenating a query string — see #89.
fn user_sql(statement: &str) -> SqlStr {
    sqlx::AssertSqlSafe(statement.to_owned()).into_sql_str()
}

/// User-authored SQL (see [`user_sql`]), ready to run.
fn user_statement(
    statement: &str,
) -> sqlx::query::Query<'static, sqlx::Postgres, sqlx::postgres::PgArguments> {
    sqlx::query(user_sql(statement))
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

    #[test]
    fn drivers_compare_by_type_and_connection_not_pool() {
        let a = SqlDriver::disconnected();
        let mut b = SqlDriver::disconnected();
        assert_eq!(a, b);
        b.connection_info.database = "other".to_string();
        assert_ne!(a, b);
    }

    #[test]
    fn a_new_driver_reports_its_connection_details() {
        let driver = SqlDriver::disconnected();
        assert!(!driver.is_connected());
        assert_eq!(driver.database_name(), "test");
        assert_eq!(driver.username(), "test");
        assert_eq!(driver.credential_id(), "");
    }
}
