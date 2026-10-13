use crate::sql::ast::Statement;
use crate::sql::lexer::{self, Keyword, Punctuation, Token, TokenKind};
use crate::sql::parser;

/// Splits `input` into individual statement source strings at top-level `;`
/// tokens. Because this operates on the lexer's token stream rather than
/// raw characters, a `;` inside a string literal, a quoted identifier, or a
/// comment never splits anything — the lexer already tokenizes those as a
/// single `StringLiteral`/`QuotedIdentifier`/`*Comment` token. Each returned
/// string is the exact original source slice for that statement (built from
/// token spans, not a rejoin of token text), so whitespace/formatting is
/// preserved exactly. Empty segments (a lone `;`, `;;`, a trailing `;`, or a
/// comment-only segment) are skipped.
///
/// On a lex error, degrades to returning the whole trimmed input as one
/// statement — an unrelated tokenizing gap shouldn't block submission for a
/// feature that's purely about splitting, not validation.
#[must_use]
pub fn split_statements(input: &str) -> Vec<String> {
    let Ok(tokens) = lexer::tokenize(input) else {
        let trimmed = input.trim();
        return if trimmed.is_empty() {
            Vec::new()
        } else {
            vec![trimmed.to_string()]
        };
    };

    let mut statements = Vec::new();
    let mut span: Option<(usize, usize)> = None;

    for token in &tokens {
        match token.kind {
            TokenKind::Eof => break,
            TokenKind::Punctuation(Punctuation::Semicolon) => {
                if let Some((start, end)) = span.take() {
                    statements.push(input[start..end].to_string());
                }
            }
            TokenKind::LineComment | TokenKind::BlockComment => {}
            _ => {
                span = Some((
                    span.map_or(token.span.start, |(start, _)| start),
                    token.span.end,
                ));
            }
        }
    }
    if let Some((start, end)) = span {
        statements.push(input[start..end].to_string());
    }

    statements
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
        Err(_) => scan_for_no_where(&tokens),
    }
}

fn scan_for_no_where(tokens: &[Token]) -> Option<String> {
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

    let table = if is_delete {
        let from_index = meaningful
            .iter()
            .position(|t| t.kind == TokenKind::Keyword(Keyword::From))?;
        meaningful.get(from_index + 1)?
    } else {
        meaningful.get(1)?
    };
    matches!(
        table.kind,
        TokenKind::Identifier | TokenKind::QuotedIdentifier
    )
    .then(|| table.text.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
