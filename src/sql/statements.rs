use crate::sql::lexer::{self, Punctuation, TokenKind};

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
}
