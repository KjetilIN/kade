//! Classifies a failed query into a specific, actionable category instead of
//! a raw error string — undefined relation/column/syntax-error/permission
//! each get their own headline (and, where it's cheap, a fix), everything
//! else falls back to a generic box with the same wording this app used
//! before this module existed.
//!
//! Split into two layers on purpose: `extract_pg_fields` is a thin adapter
//! pulling plain data out of a real `sqlx::Error` (Postgres-specific, via
//! `PgDatabaseError`), and `classify_fields` is the actual decision logic,
//! operating only on that plain data. `PgDatabaseError` has no public
//! constructor (it's only ever built by sqlx itself from a real wire
//! response), so a genuine one can only come from a live connection —
//! exercised by the e2e suite. `classify_fields` is what's unit-tested, with
//! fabricated field values standing in for what a real error would report.

mod classify;
mod headline;
mod suggestion;

use classify::{classify_fields, extract_pg_fields};
use headline::{generic_headline, timeout_headline};

use crate::db::driver::QueryError;
use crate::db::schema::SchemaSnapshot;
use crate::sql::lexer::Span;
use crate::sql::statements::statement_spans;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCategory {
    UndefinedRelation,
    UndefinedColumn,
    SyntaxError,
    PermissionDenied,
    Generic,
}

impl ErrorCategory {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::UndefinedRelation => "UNDEFINED RELATION",
            Self::UndefinedColumn => "UNDEFINED COLUMN",
            Self::SyntaxError => "SYNTAX ERROR",
            Self::PermissionDenied => "PERMISSION DENIED",
            Self::Generic => "ERROR",
        }
    }

    /// Postgres SQLSTATE -> category. The handful of constraint-violation
    /// codes `PgDatabaseError::kind()` already recognizes aren't what this
    /// feature is about (those already read fine as a raw message); these
    /// four are the ones worth a dedicated, actionable treatment.
    const fn from_sqlstate(code: &str) -> Self {
        match code.as_bytes() {
            b"42P01" => Self::UndefinedRelation,
            b"42703" => Self::UndefinedColumn,
            b"42601" => Self::SyntaxError,
            b"42501" => Self::PermissionDenied,
            _ => Self::Generic,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorSuggestion {
    pub label: String,
    /// The *entire original submission* with the fix spliced in — ready to
    /// feed straight back into the existing `split_statements` →
    /// `execute_statements` pipeline on click, same as a normal resubmission.
    pub corrected_submission: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassifiedQueryError {
    pub category: ErrorCategory,
    pub headline: String,
    /// The full raw database error text — what the monospace box shows, and
    /// what "Copy error" copies.
    pub raw_message: String,
    /// Schema-aware "did you mean `<column>`?" fix (undefined-column only).
    pub suggestion: Option<ErrorSuggestion>,
    /// Byte range into `statement_text` to underline (syntax errors only,
    /// and only when Postgres reported a position into the original query
    /// rather than an internally-generated one).
    pub position_span: Option<Span>,
    pub statement_text: String,
    pub statement_index: usize,
    pub statement_count: usize,
    /// Statements before this one, in the same submission, that ran OK.
    pub succeeded_before: usize,
    /// "Connected as `<user>` — this role may not have ..." (permission
    /// denied only).
    pub permission_detail: Option<String>,
}

/// The statement that failed, and where it sits in what the user
/// submitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FailedStatement<'a> {
    /// The complete submission, every statement included — a suggestion's
    /// fix is applied to all of it, ready to re-run.
    pub submission: &'a str,
    /// Where the failed statement is in `submission`.
    pub span: Span,
    /// 1-based position among the submission's statements. Every earlier
    /// statement ran successfully.
    pub number: usize,
    pub count: usize,
}

impl<'a> FailedStatement<'a> {
    /// Statement `index` (0-based) of `submission`, as `split_statements`
    /// splits it.
    pub fn in_submission(submission: &'a str, index: usize) -> Option<Self> {
        let spans = statement_spans(submission);
        Some(Self {
            submission,
            span: *spans.get(index)?,
            number: index + 1,
            count: spans.len(),
        })
    }

    pub fn text(&self) -> &'a str {
        &self.submission[self.span.start..self.span.end]
    }

    /// How many statements ran before this one failed.
    pub const fn succeeded_before(&self) -> usize {
        self.number - 1
    }
}

impl ClassifiedQueryError {
    /// An error with just a category and headline; the specific categories
    /// fill in the rest.
    fn new(
        category: ErrorCategory,
        headline: String,
        raw_message: &str,
        failed: &FailedStatement<'_>,
    ) -> Self {
        Self {
            category,
            headline,
            raw_message: raw_message.to_string(),
            suggestion: None,
            position_span: None,
            statement_text: failed.text().to_string(),
            statement_index: failed.number,
            statement_count: failed.count,
            succeeded_before: failed.succeeded_before(),
            permission_detail: None,
        }
    }
}

/// Classifies a statement's failure.
#[must_use]
pub fn classify(
    error: &QueryError,
    failed: &FailedStatement<'_>,
    schema: Option<&SchemaSnapshot>,
    username: &str,
) -> ClassifiedQueryError {
    let raw_message = error.to_string();
    match error {
        QueryError::Timeout { secs } => ClassifiedQueryError::new(
            ErrorCategory::Generic,
            timeout_headline(failed.number, failed.count, *secs),
            &raw_message,
            failed,
        ),
        QueryError::Sql(sql_error) => extract_pg_fields(sql_error).map_or_else(
            || generic(&raw_message, failed),
            |fields| classify_fields(&fields, &raw_message, failed, schema, username),
        ),
    }
}

/// A failure with no structured Postgres error behind it (e.g. the
/// connection dropped).
fn generic(raw_message: &str, failed: &FailedStatement<'_>) -> ClassifiedQueryError {
    ClassifiedQueryError::new(
        ErrorCategory::Generic,
        generic_headline(failed.number, failed.count, raw_message),
        raw_message,
        failed,
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn no_database_error_falls_back_to_the_original_generic_wording() {
        // What the no-`PgDatabaseError` path in `classify` produces (e.g. a
        // connection-level failure, not a query failure).
        let failed = FailedStatement::in_submission("SELECT 1", 0).unwrap();
        let result = generic("connection refused", &failed);
        assert_eq!(result.category, ErrorCategory::Generic);
        assert_eq!(result.headline, "Query failed: connection refused");
    }

    #[test]
    fn a_timeout_is_classified_as_generic_with_its_own_headline() {
        let failed = FailedStatement::in_submission("SELECT 1; SELECT pg_sleep(9)", 1).unwrap();
        let result = classify(&QueryError::Timeout { secs: 5 }, &failed, None, "kade");
        assert_eq!(result.category, ErrorCategory::Generic);
        assert_eq!(result.headline, "Statement 2 timed out after 5s.");
        assert_eq!(result.statement_text, "SELECT pg_sleep(9)");
        assert_eq!(result.succeeded_before, 1);
    }

    #[test]
    fn a_failed_statement_knows_its_place_in_the_submission() {
        let submission = "SELECT 1;\n  SELECT 2;";
        let failed = FailedStatement::in_submission(submission, 1).unwrap();
        assert_eq!(failed.text(), "SELECT 2");
        assert_eq!((failed.number, failed.count), (2, 2));
        assert_eq!(failed.succeeded_before(), 1);
        assert_eq!(FailedStatement::in_submission(submission, 2), None);
    }
}
