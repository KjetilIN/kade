//! How running a query can fail.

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_error_timeout_display_names_the_duration() {
        let error = QueryError::Timeout { secs: 30 };
        assert_eq!(error.to_string(), "query timed out after 30s");
    }

    #[test]
    fn sql_errors_display_as_themselves() {
        assert_eq!(
            QueryError::Sql(sqlx::Error::PoolClosed).to_string(),
            sqlx::Error::PoolClosed.to_string()
        );
    }
}
