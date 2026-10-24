//! Classifies a failed query into a specific, actionable category instead of
//! a raw error string — undefined relation/column/syntax-error/permission
//! each get their own headline (and, where it's cheap, a fix), everything
//! else falls back to a generic box with the same wording this app used
//! before this module existed.
//!
//! Split into two layers on purpose: [`extract_pg_fields`] is a thin adapter
//! pulling plain data out of a real `sqlx::Error` (Postgres-specific, via
//! `PgDatabaseError`), and [`classify_fields`] is the actual decision logic,
//! operating only on that plain data. `PgDatabaseError` has no public
//! constructor (it's only ever built by sqlx itself from a real wire
//! response), so a genuine one can only come from a live connection —
//! exercised by the e2e suite. `classify_fields` is what's unit-tested here,
//! with fabricated field values standing in for what a real error would
//! report.

use std::fmt::Write as _;

use crate::db::driver::QueryError;
use crate::db::schema::SchemaSnapshot;
use crate::sql::edit_distance;
use crate::sql::lexer::{self, Keyword, Span, TokenKind};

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

/// Classifies a statement's failure. `full_submission` is the complete
/// original multi-statement text the user submitted (needed to build a
/// suggestion's `corrected_submission`); `statement_text` is just the one
/// statement that failed.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn classify(
    error: &QueryError,
    full_submission: &str,
    statement_text: &str,
    statement_index: usize,
    statement_count: usize,
    succeeded_before: usize,
    schema: Option<&SchemaSnapshot>,
    username: &str,
) -> ClassifiedQueryError {
    let raw_message = error.to_string();
    match error {
        QueryError::Timeout { secs } => ClassifiedQueryError {
            category: ErrorCategory::Generic,
            headline: timeout_headline(statement_index, statement_count, *secs),
            raw_message,
            suggestion: None,
            position_span: None,
            statement_text: statement_text.to_string(),
            statement_index,
            statement_count,
            succeeded_before,
            permission_detail: None,
        },
        QueryError::Sql(sql_error) => extract_pg_fields(sql_error).map_or_else(
            || {
                generic(
                    &raw_message,
                    statement_index,
                    statement_count,
                    succeeded_before,
                    statement_text,
                )
            },
            |fields| {
                classify_fields(
                    &fields,
                    &raw_message,
                    full_submission,
                    statement_text,
                    statement_index,
                    statement_count,
                    succeeded_before,
                    schema,
                    username,
                )
            },
        ),
    }
}

/// Plain-data view of a Postgres error, extracted at the `sqlx`/`PgDatabaseError`
/// boundary so the actual classification logic below never needs a real one.
struct PgErrorFields<'a> {
    code: &'a str,
    message: &'a str,
    table: Option<&'a str>,
    column: Option<&'a str>,
    /// 1-based character offset into the *original* query; `None` also
    /// covers Postgres reporting a position into an internally-generated
    /// query (e.g. inside a view/function body) — not a position we can
    /// highlight in the user's own text.
    position: Option<usize>,
}

fn extract_pg_fields(sql_error: &sqlx::Error) -> Option<PgErrorFields<'_>> {
    let pg_error = sql_error
        .as_database_error()?
        .try_downcast_ref::<sqlx::postgres::PgDatabaseError>()?;
    let position = match pg_error.position() {
        Some(sqlx::postgres::PgErrorPosition::Original(position)) => Some(position),
        _ => None,
    };
    Some(PgErrorFields {
        code: pg_error.code(),
        message: pg_error.message(),
        table: pg_error.table(),
        column: pg_error.column(),
        position,
    })
}

#[allow(clippy::too_many_arguments)]
fn classify_fields(
    fields: &PgErrorFields<'_>,
    raw_message: &str,
    full_submission: &str,
    statement_text: &str,
    statement_index: usize,
    statement_count: usize,
    succeeded_before: usize,
    schema: Option<&SchemaSnapshot>,
    username: &str,
) -> ClassifiedQueryError {
    let mut result = ClassifiedQueryError {
        category: ErrorCategory::from_sqlstate(fields.code),
        headline: String::new(),
        raw_message: raw_message.to_string(),
        suggestion: None,
        position_span: None,
        statement_text: statement_text.to_string(),
        statement_index,
        statement_count,
        succeeded_before,
        permission_detail: None,
    };

    result.headline = match result.category {
        ErrorCategory::UndefinedRelation => {
            let relation = extract_quoted(fields.message).unwrap_or("the relation");
            build_headline(
                statement_index,
                statement_count,
                &format!("relation {relation} does not exist."),
            )
        }
        ErrorCategory::UndefinedColumn => {
            // Like undefined-relation, Postgres usually has no existing
            // column object to describe structurally here — `.column()` is
            // often `None` in practice, with the name only ever appearing in
            // the free-text message (`column "statuss" does not exist`).
            let column = fields
                .column
                .or_else(|| extract_quoted(fields.message))
                .unwrap_or("the column");
            let description = fields.table.map_or_else(
                || format!("column {column} does not exist."),
                |table| format!("column {column} does not exist on {table}."),
            );
            result.suggestion = schema.and_then(|schema| {
                build_column_suggestion(
                    schema,
                    fields.table,
                    column,
                    full_submission,
                    statement_text,
                )
            });
            build_headline(statement_index, statement_count, &description)
        }
        ErrorCategory::SyntaxError => {
            let span = fields
                .position
                .and_then(|position| byte_span_at_char_position(statement_text, position));
            result.position_span = span;
            let token_text = span.map(|span| &statement_text[span.start..span.end]);
            let guess = token_text.and_then(|token| {
                edit_distance::closest_match(token, Keyword::ALL.iter().map(|k| k.as_str()))
            });
            let mut description = token_text.map_or_else(
                || "syntax error".to_string(),
                |token| format!("unexpected token near {token}"),
            );
            if let Some(guess) = guess {
                let _ = write!(description, " — did you mean {guess}?");
            } else {
                description.push('.');
            }
            build_headline(statement_index, statement_count, &description)
        }
        ErrorCategory::PermissionDenied => {
            let table = fields.table.unwrap_or("this table");
            let verb = leading_verb(statement_text);
            result.permission_detail = Some(format!(
                "Connected as {username} — this role may not have {verb} on this table. \
                 Check the connection's grants, or ask whoever manages the database."
            ));
            build_headline(
                statement_index,
                statement_count,
                &format!("permission denied for table {table}."),
            )
        }
        ErrorCategory::Generic => generic_headline(statement_index, statement_count, raw_message),
    };

    result
}

fn generic(
    raw_message: &str,
    statement_index: usize,
    statement_count: usize,
    succeeded_before: usize,
    statement_text: &str,
) -> ClassifiedQueryError {
    ClassifiedQueryError {
        category: ErrorCategory::Generic,
        headline: generic_headline(statement_index, statement_count, raw_message),
        raw_message: raw_message.to_string(),
        suggestion: None,
        position_span: None,
        statement_text: statement_text.to_string(),
        statement_index,
        statement_count,
        succeeded_before,
        permission_detail: None,
    }
}

/// Matches the wording this app used before this module existed, for the
/// cases that still just show a raw message (no specific category applies,
/// or there's no structured Postgres error to classify at all — e.g. a
/// connection-level failure).
fn generic_headline(statement_index: usize, statement_count: usize, detail: &str) -> String {
    if statement_count > 1 {
        format!("Statement {statement_index} failed: {detail}")
    } else {
        format!("Query failed: {detail}")
    }
}

fn timeout_headline(statement_index: usize, statement_count: usize, secs: u64) -> String {
    if statement_count > 1 {
        format!("Statement {statement_index} timed out after {secs}s.")
    } else {
        format!("Query timed out after {secs}s.")
    }
}

/// For a specific category: `"Statement N failed — {description}"` in a
/// multi-statement submission (lowercase-first, continuing the dash), or
/// just the description with its first letter capitalized when there's only
/// one statement (no "Statement 1 failed" preamble needed).
fn build_headline(statement_index: usize, statement_count: usize, description: &str) -> String {
    if statement_count > 1 {
        format!("Statement {statement_index} failed — {description}")
    } else {
        capitalize_first(description)
    }
}

fn capitalize_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str()
    })
}

/// The first `"..."` substring in `message` — Postgres's undefined-relation
/// error doesn't populate a structured table field (it has no known table to
/// point at), only this free-text message, e.g. `relation "foo" does not exist`.
fn extract_quoted(message: &str) -> Option<&str> {
    let start = message.find('"')? + 1;
    let rest = &message[start..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn leading_verb(statement_text: &str) -> &'static str {
    let Ok(tokens) = lexer::tokenize(statement_text) else {
        return "access";
    };
    tokens
        .iter()
        .find_map(|token| match token.kind {
            TokenKind::Keyword(
                keyword @ (Keyword::Select | Keyword::Insert | Keyword::Update | Keyword::Delete),
            ) => Some(keyword.as_str()),
            _ => None,
        })
        .unwrap_or("access")
}

/// Every column in `schema`, scoped to `table` when Postgres named one
/// (`eq_ignore_ascii_case` since Postgres folds unquoted identifiers to
/// lowercase but `table`/table names here may differ in case), else every
/// column in every table.
fn column_candidates<'a>(schema: &'a SchemaSnapshot, table: Option<&str>) -> Vec<&'a str> {
    schema
        .schemas
        .iter()
        .flat_map(|schema| &schema.tables)
        .filter(|candidate_table| {
            table.is_none_or(|name| candidate_table.name.eq_ignore_ascii_case(name))
        })
        .flat_map(|table| table.columns.iter().map(|column| column.name.as_str()))
        .collect()
}

fn build_column_suggestion(
    schema: &SchemaSnapshot,
    table: Option<&str>,
    bad_column: &str,
    full_submission: &str,
    statement_text: &str,
) -> Option<ErrorSuggestion> {
    let candidates = column_candidates(schema, table);
    let guess = edit_distance::closest_match(bad_column, candidates.iter().copied())?;
    let span = find_identifier_span(statement_text, bad_column)?;
    let corrected_submission = splice(full_submission, statement_text, span, guess)?;
    Some(ErrorSuggestion {
        label: format!("Did you mean {guess}?"),
        corrected_submission,
    })
}

/// The span of the first identifier token in `statement_text` matching
/// `name` case-insensitively (quoted or not).
fn find_identifier_span(statement_text: &str, name: &str) -> Option<Span> {
    let tokens = lexer::tokenize(statement_text).ok()?;
    tokens
        .into_iter()
        .find(|token| {
            matches!(
                token.kind,
                TokenKind::Identifier | TokenKind::QuotedIdentifier
            ) && token.text.trim_matches('"').eq_ignore_ascii_case(name)
        })
        .map(|token| token.span)
}

/// Converts Postgres's 1-based *character* offset into `text` to the byte
/// span of whichever token contains it — so the UI can underline the whole
/// offending token (e.g. all of `form`), not a single character. `None` if
/// the offset is out of range or lands past the last real token.
fn byte_span_at_char_position(text: &str, one_based_char_pos: usize) -> Option<Span> {
    let zero_based = one_based_char_pos.checked_sub(1)?;
    let byte_offset = text.char_indices().nth(zero_based)?.0;
    let tokens = lexer::tokenize(text).ok()?;
    tokens
        .iter()
        .find(|token| {
            token.kind != TokenKind::Eof
                && token.span.start <= byte_offset
                && byte_offset < token.span.end
        })
        .map(|token| token.span)
}

/// Splices `replacement` into `full_submission` at the byte range
/// `local_span` names *within `statement_text`* (a substring of
/// `full_submission` — `split_statements` guarantees each statement's text
/// is an exact source slice, so this just locates that slice and offsets
/// into it, rather than a plain text search-and-replace that could match
/// the wrong occurrence in a different statement).
fn splice(
    full_submission: &str,
    statement_text: &str,
    local_span: Span,
    replacement: &str,
) -> Option<String> {
    let offset = full_submission.find(statement_text)?;
    let start = offset + local_span.start;
    let end = offset + local_span.end;
    if end > full_submission.len()
        || !full_submission.is_char_boundary(start)
        || !full_submission.is_char_boundary(end)
    {
        return None;
    }
    let mut result = String::with_capacity(full_submission.len() + replacement.len());
    result.push_str(&full_submission[..start]);
    result.push_str(replacement);
    result.push_str(&full_submission[end..]);
    Some(result)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::db::schema::{ColumnInfo, SchemaInfo, TableInfo};

    fn fields<'a>(
        code: &'a str,
        message: &'a str,
        table: Option<&'a str>,
        column: Option<&'a str>,
        position: Option<usize>,
    ) -> PgErrorFields<'a> {
        PgErrorFields {
            code,
            message,
            table,
            column,
            position,
        }
    }

    fn sample_schema() -> SchemaSnapshot {
        SchemaSnapshot {
            schemas: vec![SchemaInfo {
                name: "public".to_string(),
                tables: vec![
                    TableInfo {
                        name: "orders".to_string(),
                        columns: vec![
                            ColumnInfo {
                                name: "id".to_string(),
                                data_type: "integer".to_string(),
                                is_primary_key: true,
                            },
                            ColumnInfo {
                                name: "status".to_string(),
                                data_type: "text".to_string(),
                                is_primary_key: false,
                            },
                        ],
                        approx_row_count: None,
                        foreign_keys: Vec::new(),
                    },
                    TableInfo {
                        name: "customers".to_string(),
                        columns: vec![ColumnInfo {
                            name: "email".to_string(),
                            data_type: "text".to_string(),
                            is_primary_key: false,
                        }],
                        approx_row_count: None,
                        foreign_keys: Vec::new(),
                    },
                ],
            }],
        }
    }

    #[test]
    fn sqlstate_maps_to_the_right_category() {
        assert_eq!(
            ErrorCategory::from_sqlstate("42P01"),
            ErrorCategory::UndefinedRelation
        );
        assert_eq!(
            ErrorCategory::from_sqlstate("42703"),
            ErrorCategory::UndefinedColumn
        );
        assert_eq!(
            ErrorCategory::from_sqlstate("42601"),
            ErrorCategory::SyntaxError
        );
        assert_eq!(
            ErrorCategory::from_sqlstate("42501"),
            ErrorCategory::PermissionDenied
        );
        assert_eq!(
            ErrorCategory::from_sqlstate("23505"),
            ErrorCategory::Generic
        );
        assert_eq!(ErrorCategory::from_sqlstate(""), ErrorCategory::Generic);
    }

    #[test]
    fn undefined_relation_extracts_the_quoted_name_and_has_no_extras() {
        let f = fields(
            "42P01",
            r#"relation "does_not_exist_table" does not exist"#,
            None,
            None,
            None,
        );
        let statement = "SELECT * FROM does_not_exist_table";
        let result = classify_fields(
            &f,
            "error returned from database: relation \"does_not_exist_table\" does not exist",
            statement,
            statement,
            1,
            1,
            0,
            None,
            "kjetil",
        );
        assert_eq!(result.category, ErrorCategory::UndefinedRelation);
        assert_eq!(
            result.headline,
            "Relation does_not_exist_table does not exist."
        );
        assert!(result.suggestion.is_none());
        assert!(result.position_span.is_none());
        assert!(result.permission_detail.is_none());
    }

    #[test]
    fn undefined_relation_in_a_multi_statement_batch_gets_the_statement_prefix() {
        let f = fields(
            "42P01",
            r#"relation "does_not_exist_table" does not exist"#,
            None,
            None,
            None,
        );
        let result = classify_fields(
            &f,
            "raw",
            "SELECT 1; SELECT * FROM does_not_exist_table",
            "SELECT * FROM does_not_exist_table",
            2,
            2,
            1,
            None,
            "kjetil",
        );
        assert_eq!(
            result.headline,
            "Statement 2 failed — relation does_not_exist_table does not exist."
        );
        assert_eq!(result.succeeded_before, 1);
    }

    #[test]
    fn undefined_column_suggests_the_closest_real_column_scoped_to_the_table() {
        let f = fields(
            "42703",
            r#"column "statuss" does not exist"#,
            Some("orders"),
            Some("statuss"),
            None,
        );
        let schema = sample_schema();
        let statement = "SELECT id, statuss FROM orders WHERE id = 4021";
        let result = classify_fields(
            &f,
            "raw",
            statement,
            statement,
            1,
            1,
            0,
            Some(&schema),
            "kjetil",
        );
        assert_eq!(result.category, ErrorCategory::UndefinedColumn);
        assert_eq!(result.headline, "Column statuss does not exist on orders.");
        let suggestion = result.suggestion.expect("expected a suggestion");
        assert_eq!(suggestion.label, "Did you mean status?");
        assert_eq!(
            suggestion.corrected_submission,
            "SELECT id, status FROM orders WHERE id = 4021"
        );
    }

    #[test]
    fn undefined_column_with_no_table_hint_searches_every_table() {
        let f = fields(
            "42703",
            r#"column "emial" does not exist"#,
            None,
            Some("emial"),
            None,
        );
        let schema = sample_schema();
        let statement = "SELECT emial FROM customers";
        let result = classify_fields(
            &f,
            "raw",
            statement,
            statement,
            1,
            1,
            0,
            Some(&schema),
            "kjetil",
        );
        let suggestion = result.suggestion.expect("expected a suggestion");
        assert_eq!(suggestion.label, "Did you mean email?");
    }

    #[test]
    fn undefined_column_falls_back_to_the_quoted_name_in_the_message_when_the_field_is_unset() {
        // Observed against a real Postgres server: `.column()` is `None`
        // here (no existing column object to describe structurally, same
        // situation as undefined-relation) — only the message has the name.
        let f = fields(
            "42703",
            r#"column "statuss" does not exist"#,
            None,
            None,
            None,
        );
        let schema = sample_schema();
        let statement = "SELECT id, statuss FROM orders WHERE id = 4021";
        let result = classify_fields(
            &f,
            "raw",
            statement,
            statement,
            1,
            1,
            0,
            Some(&schema),
            "kjetil",
        );
        assert_eq!(result.headline, "Column statuss does not exist.");
        let suggestion = result.suggestion.expect("expected a suggestion");
        assert_eq!(suggestion.label, "Did you mean status?");
        assert_eq!(
            suggestion.corrected_submission,
            "SELECT id, status FROM orders WHERE id = 4021"
        );
    }

    #[test]
    fn undefined_column_without_a_schema_has_no_suggestion() {
        let f = fields(
            "42703",
            r#"column "statuss" does not exist"#,
            Some("orders"),
            Some("statuss"),
            None,
        );
        let statement = "SELECT statuss FROM orders";
        let result = classify_fields(&f, "raw", statement, statement, 1, 1, 0, None, "kjetil");
        assert!(result.suggestion.is_none());
    }

    #[test]
    fn undefined_column_with_no_close_match_has_no_suggestion() {
        let f = fields(
            "42703",
            r#"column "zzz" does not exist"#,
            Some("orders"),
            Some("zzz"),
            None,
        );
        let schema = sample_schema();
        let statement = "SELECT zzz FROM orders";
        let result = classify_fields(
            &f,
            "raw",
            statement,
            statement,
            1,
            1,
            0,
            Some(&schema),
            "kjetil",
        );
        assert!(result.suggestion.is_none());
    }

    #[test]
    fn syntax_error_underlines_the_bad_token_and_guesses_the_keyword() {
        let statement = "SELECT * FORM orders";
        // 1-based character position of "FORM" (10th character).
        let f = fields(
            "42601",
            "syntax error at or near \"FORM\"",
            None,
            None,
            Some(10),
        );
        let result = classify_fields(&f, "raw", statement, statement, 1, 1, 0, None, "kjetil");
        assert_eq!(result.category, ErrorCategory::SyntaxError);
        let span = result.position_span.expect("expected a position span");
        assert_eq!(&statement[span.start..span.end], "FORM");
        assert_eq!(
            result.headline,
            "Unexpected token near FORM — did you mean FROM?"
        );
    }

    #[test]
    fn syntax_error_with_no_keyword_guess_just_ends_with_a_period() {
        let statement = "SELECT * ZZZZZ orders";
        let f = fields("42601", "syntax error", None, None, Some(10));
        let result = classify_fields(&f, "raw", statement, statement, 1, 1, 0, None, "kjetil");
        assert!(result.headline.ends_with('.'));
        assert!(!result.headline.contains("did you mean"));
    }

    #[test]
    fn syntax_error_with_no_position_has_no_span_but_still_classifies() {
        let f = fields("42601", "syntax error", None, None, None);
        let statement = "SELECT FROM";
        let result = classify_fields(&f, "raw", statement, statement, 1, 1, 0, None, "kjetil");
        assert_eq!(result.category, ErrorCategory::SyntaxError);
        assert!(result.position_span.is_none());
        assert_eq!(result.headline, "Syntax error.");
    }

    #[test]
    fn permission_denied_names_the_role_table_and_verb() {
        let f = fields(
            "42501",
            "permission denied for table payments",
            Some("payments"),
            None,
            None,
        );
        let statement = "DELETE FROM payments WHERE status = 'failed'";
        let result = classify_fields(&f, "raw", statement, statement, 1, 1, 0, None, "kjetil");
        assert_eq!(result.category, ErrorCategory::PermissionDenied);
        assert_eq!(result.headline, "Permission denied for table payments.");
        let detail = result
            .permission_detail
            .expect("expected a permission detail");
        assert!(detail.contains("kjetil"));
        assert!(detail.contains("DELETE"));
    }

    #[test]
    fn unrecognized_sqlstate_falls_back_to_the_original_generic_wording() {
        let f = fields(
            "23505",
            "duplicate key value violates unique constraint",
            None,
            None,
            None,
        );
        let statement = "INSERT INTO customers (email) VALUES ('a@example.com')";
        let result = classify_fields(
            &f,
            "error returned from database: duplicate key value violates unique constraint",
            statement,
            statement,
            1,
            1,
            0,
            None,
            "kjetil",
        );
        assert_eq!(result.category, ErrorCategory::Generic);
        assert_eq!(
            result.headline,
            "Query failed: error returned from database: duplicate key value violates unique constraint"
        );
    }

    #[test]
    fn unrecognized_sqlstate_in_a_multi_statement_batch_uses_the_statement_wording() {
        let f = fields("23505", "duplicate key", None, None, None);
        let result = classify_fields(&f, "raw detail", "stmt", "stmt", 3, 3, 2, None, "kjetil");
        assert_eq!(result.headline, "Statement 3 failed: raw detail");
    }

    #[test]
    fn no_database_error_falls_back_to_the_original_generic_wording() {
        // What `generic()`/the no-PgDatabaseError path in `classify` produces
        // directly (e.g. a connection-level failure, not a query failure).
        let result = generic("connection refused", 1, 1, 0, "SELECT 1");
        assert_eq!(result.category, ErrorCategory::Generic);
        assert_eq!(result.headline, "Query failed: connection refused");
    }

    #[test]
    fn timeout_headline_matches_the_original_single_statement_wording() {
        assert_eq!(timeout_headline(1, 1, 30), "Query timed out after 30s.");
    }

    #[test]
    fn timeout_headline_matches_the_original_multi_statement_wording() {
        assert_eq!(
            timeout_headline(2, 2, 30),
            "Statement 2 timed out after 30s."
        );
    }

    #[test]
    fn extract_quoted_finds_the_first_quoted_substring() {
        assert_eq!(
            extract_quoted(r#"relation "foo" does not exist"#),
            Some("foo")
        );
        assert_eq!(extract_quoted("no quotes here"), None);
    }

    #[test]
    fn byte_span_at_char_position_finds_the_containing_token() {
        let span = byte_span_at_char_position("SELECT * FORM orders", 10).unwrap();
        assert_eq!(&"SELECT * FORM orders"[span.start..span.end], "FORM");
    }

    #[test]
    fn byte_span_at_char_position_handles_multibyte_text_by_character_not_byte() {
        // "héllo " is 6 characters but 7 bytes (é is 2 bytes) — position 7
        // (1-based) is the character "w", which starts at byte 8.
        let text = "héllo world";
        let span = byte_span_at_char_position(text, 7).unwrap();
        assert_eq!(&text[span.start..span.end], "world");
    }

    #[test]
    fn byte_span_at_char_position_is_none_out_of_range() {
        assert_eq!(byte_span_at_char_position("SELECT 1", 1000), None);
    }

    #[test]
    fn splice_replaces_only_the_named_statement_within_the_full_submission() {
        let result = splice(
            "SELECT 1; SELECT statuss FROM orders",
            "SELECT statuss FROM orders",
            Span { start: 7, end: 14 },
            "status",
        );
        assert_eq!(
            result,
            Some("SELECT 1; SELECT status FROM orders".to_string())
        );
    }

    #[test]
    fn find_identifier_span_matches_case_insensitively() {
        let span = find_identifier_span("SELECT STATUSS FROM orders", "statuss").unwrap();
        assert_eq!(
            &"SELECT STATUSS FROM orders"[span.start..span.end],
            "STATUSS"
        );
    }

    #[test]
    fn leading_verb_identifies_the_statement_kind() {
        assert_eq!(leading_verb("DELETE FROM t WHERE x = 1"), "DELETE");
        assert_eq!(leading_verb("UPDATE t SET x = 1"), "UPDATE");
        assert_eq!(leading_verb("SELECT * FROM t"), "SELECT");
        assert_eq!(leading_verb("INSERT INTO t VALUES (1)"), "INSERT");
    }
}
