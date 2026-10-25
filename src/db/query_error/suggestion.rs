//! "Did you mean `status`?" for an undefined column: the closest real
//! column, and the whole submission with the fix applied, ready to re-run.

use super::{ErrorSuggestion, FailedStatement};
use crate::db::schema::SchemaSnapshot;
use crate::sql::edit_distance;
use crate::sql::lexer::Span;
use crate::sql::span::find_identifier_span;

pub fn build_column_suggestion(
    schema: &SchemaSnapshot,
    table: Option<&str>,
    bad_column: &str,
    failed: &FailedStatement<'_>,
) -> Option<ErrorSuggestion> {
    let candidates = column_candidates(schema, table);
    let guess = edit_distance::closest_match(bad_column, candidates.iter().copied())?;
    let span = find_identifier_span(failed.text(), bad_column)?;
    let corrected_submission = splice(failed, span, guess)?;
    Some(ErrorSuggestion {
        label: format!("Did you mean {guess}?"),
        corrected_submission,
    })
}

/// Every column in `schema`, scoped to `table` when Postgres named one
/// (`eq_ignore_ascii_case` since Postgres folds unquoted identifiers to
/// lowercase but `table`/table names here may differ in case), else every
/// column in every table.
fn column_candidates<'a>(schema: &'a SchemaSnapshot, table: Option<&str>) -> Vec<&'a str> {
    schema
        .tables()
        .filter(|(_, candidate)| table.is_none_or(|name| candidate.name.eq_ignore_ascii_case(name)))
        .flat_map(|(_, table)| table.columns.iter().map(|column| column.name.as_str()))
        .collect()
}

/// The whole submission with `replacement` put in place of `local_span`, a
/// byte range within the failed statement.
fn splice(failed: &FailedStatement<'_>, local_span: Span, replacement: &str) -> Option<String> {
    let submission = failed.submission;
    let start = failed.span.start + local_span.start;
    let end = failed.span.start + local_span.end;
    if end > failed.span.end
        || !submission.is_char_boundary(start)
        || !submission.is_char_boundary(end)
    {
        return None;
    }
    let mut result = String::with_capacity(submission.len() + replacement.len());
    result.push_str(&submission[..start]);
    result.push_str(replacement);
    result.push_str(&submission[end..]);
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::test_support::{snapshot, table};

    fn failed(submission: &str, index: usize) -> FailedStatement<'_> {
        FailedStatement::in_submission(submission, index).expect("the statement exists")
    }

    #[test]
    fn splice_replaces_only_the_named_statement_within_the_full_submission() {
        let result = splice(
            &failed("SELECT 1; SELECT statuss FROM orders", 1),
            Span { start: 7, end: 14 },
            "status",
        );
        assert_eq!(
            result,
            Some("SELECT 1; SELECT status FROM orders".to_string())
        );
    }

    #[test]
    fn splice_refuses_a_span_outside_the_statement() {
        assert_eq!(
            splice(
                &failed("SELECT 1; SELECT 2", 0),
                Span { start: 7, end: 12 },
                "x"
            ),
            None
        );
    }

    #[test]
    fn candidates_are_scoped_to_the_named_table_ignoring_case() {
        let schema = snapshot(vec![
            table("orders", &["id", "status"], &[]),
            table("customers", &["email"], &[]),
        ]);
        assert_eq!(column_candidates(&schema, Some("ORDERS")), ["id", "status"]);
        assert_eq!(column_candidates(&schema, None), ["id", "status", "email"]);
        assert!(column_candidates(&schema, Some("nope")).is_empty());
    }
}
