//! Finding tokens in SQL text by position or by name, for pointing at the
//! part of a statement an error is about.

use crate::sql::lexer::{self, Span, TokenKind};

/// The span of the first identifier token in `text` matching `name`
/// case-insensitively (quoted or not).
pub fn find_identifier_span(text: &str, name: &str) -> Option<Span> {
    let tokens = lexer::tokenize(text).ok()?;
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

/// The byte span of the token containing Postgres's 1-based *character*
/// position into `text` — so the UI can underline the whole offending token
/// (e.g. all of `form`), not a single character. `None` if the position is
/// out of range or lands past the last real token.
pub fn token_span_at_char_position(text: &str, one_based_char_pos: usize) -> Option<Span> {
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn find_identifier_span_matches_case_insensitively() {
        let span = find_identifier_span("SELECT STATUSS FROM orders", "statuss").unwrap();
        assert_eq!(
            &"SELECT STATUSS FROM orders"[span.start..span.end],
            "STATUSS"
        );
    }

    #[test]
    fn find_identifier_span_matches_quoted_identifiers_and_skips_strings() {
        let text = "SELECT 'statuss', \"Statuss\" FROM orders";
        let span = find_identifier_span(text, "statuss").unwrap();
        assert_eq!(&text[span.start..span.end], "\"Statuss\"");
        assert_eq!(find_identifier_span("SELECT 1", "x"), None);
    }

    #[test]
    fn token_span_at_char_position_finds_the_containing_token() {
        let span = token_span_at_char_position("SELECT * FORM orders", 10).unwrap();
        assert_eq!(&"SELECT * FORM orders"[span.start..span.end], "FORM");
    }

    #[test]
    fn token_span_at_char_position_counts_characters_not_bytes() {
        // "héllo " is 6 characters but 7 bytes (é is 2 bytes) — position 7
        // (1-based) is the character "w", which starts at byte 8.
        let text = "héllo world";
        let span = token_span_at_char_position(text, 7).unwrap();
        assert_eq!(&text[span.start..span.end], "world");
    }

    #[test]
    fn token_span_at_char_position_is_none_out_of_range() {
        assert_eq!(token_span_at_char_position("SELECT 1", 1000), None);
        assert_eq!(token_span_at_char_position("SELECT 1", 0), None);
    }

    #[test]
    fn token_span_at_char_position_is_none_on_whitespace() {
        assert_eq!(token_span_at_char_position("SELECT  1", 7), None);
    }
}
