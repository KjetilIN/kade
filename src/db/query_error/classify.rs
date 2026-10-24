//! The classification itself, on plain data pulled out of a Postgres
//! error (see [`PgErrorFields`]), so it can be unit-tested without a live
//! database.

use std::fmt::Write as _;

use super::headline::{build_headline, generic_headline};
use super::suggestion::build_column_suggestion;
use super::{ClassifiedQueryError, ErrorCategory, FailedStatement};
use crate::db::schema::SchemaSnapshot;
use crate::sql::edit_distance;
use crate::sql::lexer::{self, Keyword, TokenKind};
use crate::sql::span::token_span_at_char_position;

/// Plain-data view of a Postgres error, extracted at the
/// `sqlx`/`PgDatabaseError` boundary so the classification below never
/// needs a real one.
pub struct PgErrorFields<'a> {
    pub code: &'a str,
    pub message: &'a str,
    pub table: Option<&'a str>,
    pub column: Option<&'a str>,
    /// 1-based character offset into the *original* query; `None` also
    /// covers Postgres reporting a position into an internally-generated
    /// query (e.g. inside a view/function body) — not a position we can
    /// highlight in the user's own text.
    pub position: Option<usize>,
}

/// The Postgres fields of `sql_error`, or `None` when it isn't a database
/// error (e.g. the connection dropped).
pub fn extract_pg_fields(sql_error: &sqlx::Error) -> Option<PgErrorFields<'_>> {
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

pub fn classify_fields(
    fields: &PgErrorFields<'_>,
    raw_message: &str,
    failed: &FailedStatement<'_>,
    schema: Option<&SchemaSnapshot>,
    username: &str,
) -> ClassifiedQueryError {
    let category = ErrorCategory::from_sqlstate(fields.code);
    let mut result = ClassifiedQueryError::new(category, String::new(), raw_message, failed);
    let headline = |description: &str| build_headline(failed.number, failed.count, description);

    result.headline = match category {
        ErrorCategory::UndefinedRelation => {
            let relation = extract_quoted(fields.message).unwrap_or("the relation");
            headline(&format!("relation {relation} does not exist."))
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
            result.suggestion = schema
                .and_then(|schema| build_column_suggestion(schema, fields.table, column, failed));
            headline(&fields.table.map_or_else(
                || format!("column {column} does not exist."),
                |table| format!("column {column} does not exist on {table}."),
            ))
        }
        ErrorCategory::SyntaxError => {
            let statement = failed.text();
            let span = fields
                .position
                .and_then(|position| token_span_at_char_position(statement, position));
            result.position_span = span;
            let token_text = span.map(|span| &statement[span.start..span.end]);
            headline(&syntax_error_description(token_text))
        }
        ErrorCategory::PermissionDenied => {
            let table = fields.table.unwrap_or("this table");
            let verb = leading_verb(failed.text());
            result.permission_detail = Some(format!(
                "Connected as {username} — this role may not have {verb} on this table. \
                 Check the connection's grants, or ask whoever manages the database."
            ));
            headline(&format!("permission denied for table {table}."))
        }
        ErrorCategory::Generic => generic_headline(failed.number, failed.count, raw_message),
    };

    result
}

/// "unexpected token near FORM — did you mean FROM?", or as much of that
/// as is known.
fn syntax_error_description(token_text: Option<&str>) -> String {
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
    description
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

/// The statement's kind as a privilege name, or "access".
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::db::schema::test_support::{snapshot, table};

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

    /// A submission of just `statement`.
    fn single(statement: &str) -> FailedStatement<'_> {
        in_batch(statement, 0)
    }

    /// Statement `index` (0-based) of `submission`.
    fn in_batch(submission: &str, index: usize) -> FailedStatement<'_> {
        FailedStatement::in_submission(submission, index).expect("the statement exists")
    }

    fn sample_schema() -> SchemaSnapshot {
        snapshot(vec![
            table("orders", &["id", "status"], &[]),
            table("customers", &["email"], &[]),
        ])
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
            &single(statement),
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
        let result = classify_fields(&f, "raw", &single(statement), Some(&schema), "kjetil");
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
        let result = classify_fields(&f, "raw", &single(statement), Some(&schema), "kjetil");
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
        let result = classify_fields(&f, "raw", &single(statement), Some(&schema), "kjetil");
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
        let result = classify_fields(&f, "raw", &single(statement), None, "kjetil");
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
        let result = classify_fields(&f, "raw", &single(statement), Some(&schema), "kjetil");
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
        let result = classify_fields(&f, "raw", &single(statement), None, "kjetil");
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
        let result = classify_fields(&f, "raw", &single(statement), None, "kjetil");
        assert!(result.headline.ends_with('.'));
        assert!(!result.headline.contains("did you mean"));
    }

    #[test]
    fn syntax_error_with_no_position_has_no_span_but_still_classifies() {
        let f = fields("42601", "syntax error", None, None, None);
        let statement = "SELECT FROM";
        let result = classify_fields(&f, "raw", &single(statement), None, "kjetil");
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
        let result = classify_fields(&f, "raw", &single(statement), None, "kjetil");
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
            &single(statement),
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
    fn extract_quoted_finds_the_first_quoted_substring() {
        assert_eq!(
            extract_quoted(r#"relation "foo" does not exist"#),
            Some("foo")
        );
        assert_eq!(extract_quoted("no quotes here"), None);
    }

    #[test]
    fn leading_verb_identifies_the_statement_kind() {
        assert_eq!(leading_verb("DELETE FROM t WHERE x = 1"), "DELETE");
        assert_eq!(leading_verb("UPDATE t SET x = 1"), "UPDATE");
        assert_eq!(leading_verb("SELECT * FROM t"), "SELECT");
        assert_eq!(leading_verb("INSERT INTO t VALUES (1)"), "INSERT");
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
    fn undefined_relation_in_a_multi_statement_batch_gets_the_statement_prefix() {
        let f = fields(
            "42P01",
            r#"relation "does_not_exist_table" does not exist"#,
            None,
            None,
            None,
        );
        let submission = "SELECT 1; SELECT * FROM does_not_exist_table";
        let result = classify_fields(&f, "raw", &in_batch(submission, 1), None, "kjetil");
        assert_eq!(
            result.headline,
            "Statement 2 failed — relation does_not_exist_table does not exist."
        );
        assert_eq!(result.statement_text, "SELECT * FROM does_not_exist_table");
        assert_eq!(result.succeeded_before, 1);
    }

    #[test]
    fn unrecognized_sqlstate_in_a_multi_statement_batch_uses_the_statement_wording() {
        let f = fields("23505", "duplicate key", None, None, None);
        let result = classify_fields(&f, "raw detail", &in_batch("a; b; stmt", 2), None, "kjetil");
        assert_eq!(result.headline, "Statement 3 failed: raw detail");
    }

    #[test]
    fn the_suggestion_fixes_the_failed_statement_even_when_its_text_appears_earlier() {
        // Regression: the fix used to be spliced at the first occurrence of
        // the statement's text, here inside the first statement's string.
        let f = fields(
            "42703",
            r#"column "statuss" does not exist"#,
            Some("orders"),
            Some("statuss"),
            None,
        );
        let schema = sample_schema();
        let submission =
            "INSERT INTO log VALUES ('SELECT statuss FROM orders'); SELECT statuss FROM orders";
        let result = classify_fields(&f, "raw", &in_batch(submission, 1), Some(&schema), "kjetil");
        assert_eq!(
            result
                .suggestion
                .expect("expected a suggestion")
                .corrected_submission,
            "INSERT INTO log VALUES ('SELECT statuss FROM orders'); SELECT status FROM orders"
        );
    }

    #[test]
    fn an_unknown_role_or_verb_still_reads_naturally() {
        let f = fields("42501", "permission denied", None, None, None);
        let result = classify_fields(&f, "raw", &single("TRUNCATE x"), None, "app");
        assert_eq!(result.headline, "Permission denied for table this table.");
        assert!(result
            .permission_detail
            .expect("expected a permission detail")
            .contains("may not have access"));
    }

    #[test]
    fn extract_quoted_needs_a_closing_quote() {
        assert_eq!(extract_quoted(r#"relation "foo"#), None);
        assert_eq!(extract_quoted(r#""""#), Some(""));
    }

    #[test]
    fn leading_verb_defaults_to_access() {
        assert_eq!(leading_verb("TRUNCATE t"), "access");
        assert_eq!(leading_verb("SELECT @"), "access");
    }
}
