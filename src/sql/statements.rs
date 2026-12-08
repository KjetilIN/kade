use crate::sql::ast::Statement;
use crate::sql::classify::{affected_tables, classify_sql, StatementKind};
use crate::sql::lexer::{self, Keyword, Punctuation, Span, Token, TokenKind};
use crate::sql::parser;

/// Splits `input` into individual statement source strings at top-level `;`
/// tokens. Because this operates on the lexer's token stream rather than
/// raw characters, a `;` inside a string literal, a quoted identifier, or a
/// comment never splits anything — the lexer already tokenizes those as a
/// single `StringLiteral`/`QuotedIdentifier`/`*Comment` token. Each returned
/// string is the exact original source slice for that statement (see
/// [`statement_spans`]), so whitespace/formatting is preserved exactly.
/// Empty segments (a lone `;`, `;;`, a trailing `;`, or a comment-only
/// segment) are skipped.
#[must_use]
pub fn split_statements(input: &str) -> Vec<String> {
    statement_spans(input)
        .into_iter()
        .map(|span| input[span.start..span.end].to_string())
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SingleStatementError {
    Empty,
    Multiple(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadOnlyStatementError {
    Count(SingleStatementError),
    NotReadOnly,
}

pub fn single_statement(input: &str) -> Result<String, SingleStatementError> {
    let mut statements = split_statements(input);
    match statements.len() {
        0 => Err(SingleStatementError::Empty),
        1 => Ok(statements.remove(0)),
        count => Err(SingleStatementError::Multiple(count)),
    }
}

pub fn read_only_statement(input: &str) -> Result<String, ReadOnlyStatementError> {
    let statement = single_statement(input).map_err(ReadOnlyStatementError::Count)?;
    if classify_sql(&statement) == StatementKind::ReadOnly {
        Ok(statement)
    } else {
        Err(ReadOnlyStatementError::NotReadOnly)
    }
}

/// Where each statement of `input` is, as [`split_statements`] splits it:
/// from its first token to its last, leaving out comments around it.
///
/// On a lex error, degrades to the whole trimmed input as one statement —
/// an unrelated tokenizing gap shouldn't block submission for a feature
/// that's purely about splitting, not validation.
#[must_use]
pub fn statement_spans(input: &str) -> Vec<Span> {
    let Ok(tokens) = lexer::tokenize(input) else {
        let start = input.len() - input.trim_start().len();
        let end = input.trim_end().len();
        return if start < end {
            vec![Span { start, end }]
        } else {
            Vec::new()
        };
    };

    let mut spans = Vec::new();
    let mut current: Option<Span> = None;

    for token in &tokens {
        match token.kind {
            TokenKind::Eof => break,
            TokenKind::Punctuation(Punctuation::Semicolon) => spans.extend(current.take()),
            TokenKind::LineComment | TokenKind::BlockComment => {}
            _ => {
                current = Some(Span {
                    start: current.map_or(token.span.start, |span| span.start),
                    end: token.span.end,
                });
            }
        }
    }
    spans.extend(current);
    spans
}

/// Flags DELETE/UPDATE statements with no WHERE clause — each would affect
/// every row in its table (#90). Returns `(1-indexed statement number,
/// table name)` for each one found, in submission order.
#[must_use]
pub fn statements_needing_confirmation(statements: &[String]) -> Vec<(usize, String)> {
    statements
        .iter()
        .enumerate()
        .filter_map(|(index, stmt)| needs_confirmation(stmt).map(|table| (index + 1, table)))
        .collect()
}

/// Prefers a full parse (an exact AST check); when a statement doesn't
/// parse (e.g. it uses a JOIN — the parser's grammar is intentionally
/// incomplete per #40), falls back to a lightweight token scan. Favors
/// over-warning on unparseable input over silently skipping the check.
fn needs_confirmation(stmt: &str) -> Option<String> {
    let tokens = lexer::tokenize(stmt).ok()?;
    match parser::parse(&tokens) {
        Ok(Statement::Delete(delete)) if delete.where_clause.is_none() => Some(delete.table),
        Ok(Statement::Update(update)) if update.where_clause.is_none() => Some(update.table),
        Ok(_) => None,
        Err(_) => scan_for_no_where(stmt, &tokens),
    }
}

fn scan_for_no_where(stmt: &str, tokens: &[Token]) -> Option<String> {
    let meaningful: Vec<&Token> = tokens
        .iter()
        .filter(|t| !matches!(t.kind, TokenKind::LineComment | TokenKind::BlockComment))
        .collect();

    let is_delete = meaningful
        .first()
        .is_some_and(|t| t.kind == TokenKind::Keyword(Keyword::Delete));
    let is_update = meaningful
        .first()
        .is_some_and(|t| t.kind == TokenKind::Keyword(Keyword::Update));
    if !is_delete && !is_update {
        return None;
    }

    let has_where = meaningful
        .iter()
        .any(|t| t.kind == TokenKind::Keyword(Keyword::Where));
    if has_where {
        return None;
    }

    // `stmt` is a single statement that lexed cleanly, so its target is
    // the first name `affected_tables` reads.
    affected_tables(stmt).into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_one_statement_and_preserves_its_source() {
        assert_eq!(
            single_statement("-- only a comment"),
            Err(SingleStatementError::Empty)
        );
        assert_eq!(
            single_statement("SELECT 1; SELECT 2"),
            Err(SingleStatementError::Multiple(2))
        );
        assert_eq!(
            read_only_statement(" SELECT ';' ;"),
            Ok("SELECT ';'".to_string())
        );
        assert_eq!(
            read_only_statement("DELETE FROM t"),
            Err(ReadOnlyStatementError::NotReadOnly)
        );
    }

    #[test]
    fn splits_two_statements_on_a_semicolon() {
        assert_eq!(
            split_statements("SELECT 1; SELECT 2"),
            vec!["SELECT 1".to_string(), "SELECT 2".to_string()]
        );
    }

    #[test]
    fn trailing_semicolon_does_not_add_an_empty_statement() {
        assert_eq!(split_statements("SELECT 1;"), vec!["SELECT 1".to_string()]);
    }

    #[test]
    fn no_trailing_semicolon_still_captures_the_last_statement() {
        assert_eq!(split_statements("SELECT 1"), vec!["SELECT 1".to_string()]);
    }

    #[test]
    fn double_semicolon_does_not_add_an_empty_statement_between() {
        assert_eq!(
            split_statements("SELECT 1;; SELECT 2"),
            vec!["SELECT 1".to_string(), "SELECT 2".to_string()]
        );
    }

    #[test]
    fn whitespace_only_input_yields_no_statements() {
        assert!(split_statements("   ").is_empty());
        assert!(split_statements("").is_empty());
    }

    #[test]
    fn semicolon_inside_a_string_literal_does_not_split() {
        assert_eq!(
            split_statements("SELECT 'a;b'"),
            vec!["SELECT 'a;b'".to_string()]
        );
    }

    #[test]
    fn semicolon_inside_a_quoted_identifier_does_not_split() {
        assert_eq!(
            split_statements(r#"SELECT "weird;name""#),
            vec![r#"SELECT "weird;name""#.to_string()]
        );
    }

    #[test]
    fn semicolon_inside_a_line_comment_does_not_split() {
        // The trailing comment isn't meaningful to execution, so it's
        // excluded from the statement text, same as a comment-only segment
        // between two semicolons.
        assert_eq!(
            split_statements("SELECT 1 -- a;b\n"),
            vec!["SELECT 1".to_string()]
        );
    }

    #[test]
    fn a_comment_only_segment_between_semicolons_is_skipped() {
        assert_eq!(
            split_statements("SELECT 1; -- just a comment\n; SELECT 2"),
            vec!["SELECT 1".to_string(), "SELECT 2".to_string()]
        );
    }

    #[test]
    fn preserves_original_whitespace_within_a_statement() {
        assert_eq!(
            split_statements("SELECT   1   FROM  t"),
            vec!["SELECT   1   FROM  t".to_string()]
        );
    }

    #[test]
    fn lex_error_falls_back_to_the_whole_trimmed_input_as_one_statement() {
        assert_eq!(
            split_statements("  SELECT @foo  "),
            vec!["SELECT @foo".to_string()]
        );
    }

    #[test]
    fn delete_without_where_is_flagged() {
        let result = statements_needing_confirmation(&["DELETE FROM customers".to_string()]);
        assert_eq!(result, vec![(1, "customers".to_string())]);
    }

    #[test]
    fn delete_with_where_is_not_flagged() {
        let result =
            statements_needing_confirmation(&["DELETE FROM customers WHERE id = 1".to_string()]);
        assert!(result.is_empty());
    }

    #[test]
    fn update_without_where_is_flagged() {
        let result =
            statements_needing_confirmation(&["UPDATE customers SET email = 'x'".to_string()]);
        assert_eq!(result, vec![(1, "customers".to_string())]);
    }

    #[test]
    fn update_with_where_is_not_flagged() {
        let result = statements_needing_confirmation(&[
            "UPDATE customers SET email = 'x' WHERE id = 1".to_string(),
        ]);
        assert!(result.is_empty());
    }

    #[test]
    fn select_and_insert_are_never_flagged() {
        let result = statements_needing_confirmation(&[
            "SELECT * FROM customers".to_string(),
            "INSERT INTO customers (id) VALUES (1)".to_string(),
        ]);
        assert!(result.is_empty());
    }

    #[test]
    fn only_the_flagged_statement_in_a_mixed_batch_is_reported() {
        let result = statements_needing_confirmation(&[
            "SELECT 1".to_string(),
            "DELETE FROM customers".to_string(),
            "UPDATE customers SET email = 'x' WHERE id = 1".to_string(),
        ]);
        assert_eq!(result, vec![(2, "customers".to_string())]);
    }

    #[test]
    fn unparseable_delete_without_where_falls_back_to_the_token_scan() {
        // A JOIN isn't supported by the parser's grammar yet, so this fails
        // to parse — the fallback scan should still catch the missing WHERE.
        let result = statements_needing_confirmation(&[
            "DELETE FROM customers JOIN orders ON orders.customer_id = customers.id".to_string(),
        ]);
        assert_eq!(result, vec![(1, "customers".to_string())]);
    }

    #[test]
    fn unparseable_statement_with_where_is_not_flagged_by_the_fallback_scan() {
        let result = statements_needing_confirmation(&[
            "DELETE FROM customers JOIN orders ON orders.customer_id = customers.id WHERE customers.id = 1"
                .to_string(),
        ]);
        assert!(result.is_empty());
    }

    #[test]
    fn statement_spans_point_at_each_statement_in_the_source() {
        let input = "SELECT 1; -- note\n  SELECT 2 ;";
        let spans = statement_spans(input);
        let texts: Vec<&str> = spans.iter().map(|s| &input[s.start..s.end]).collect();
        assert_eq!(texts, ["SELECT 1", "SELECT 2"]);
    }

    #[test]
    fn statement_spans_of_an_unlexable_input_cover_it_trimmed() {
        let input = "  SELECT @foo  ";
        let spans = statement_spans(input);
        assert_eq!(spans.len(), 1);
        assert_eq!(&input[spans[0].start..spans[0].end], "SELECT @foo");
        assert!(statement_spans("   ").is_empty());
    }
}
