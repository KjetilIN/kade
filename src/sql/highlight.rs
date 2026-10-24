//! SQL syntax-highlighting shared by the query editor, SQL code blocks in
//! the agent panel, and the classified query-error display: SQL text as
//! runs tagged with what kind of token each is (the UI picks the colors),
//! plus marking one byte range (the offending token) for an error
//! underline.

use crate::sql::lexer::{self, Span, TokenKind};

/// What a run of SQL text is, for coloring it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Syntax {
    Keyword,
    String,
    Number,
    /// Operators and punctuation.
    Operator,
    Comment,
    /// Identifiers, whitespace and anything unrecognized.
    Plain,
}

impl From<TokenKind> for Syntax {
    fn from(kind: TokenKind) -> Self {
        match kind {
            TokenKind::Keyword(_) => Self::Keyword,
            TokenKind::StringLiteral => Self::String,
            TokenKind::IntegerLiteral | TokenKind::FloatLiteral => Self::Number,
            TokenKind::Operator(_) | TokenKind::Punctuation(_) => Self::Operator,
            TokenKind::LineComment | TokenKind::BlockComment => Self::Comment,
            TokenKind::Identifier | TokenKind::QuotedIdentifier | TokenKind::Eof => Self::Plain,
        }
    }
}

/// Splits `text` into runs that reconstruct it exactly when concatenated,
/// each tagged with its [`Syntax`] from the lexer's token stream.
/// Whitespace between tokens (the lexer doesn't emit tokens for it) is
/// re-inserted from the original text via each token's span. A lex error
/// (an unrecognized character) only un-styles that one character — tokens
/// before and after it keep highlighting, rather than one stray character
/// blanking out the whole query.
#[must_use]
pub fn highlighted_spans(text: &str) -> Vec<(String, Syntax)> {
    let mut spans = Vec::new();
    let mut offset = 0;
    while offset < text.len() {
        let remainder = &text[offset..];
        match lexer::tokenize(remainder) {
            Ok(tokens) => {
                push_token_spans(remainder, &tokens, &mut spans);
                break;
            }
            Err(error) => {
                // Everything up to the bad character was already proven
                // lexable (tokenize only fails *at* the unrecognized
                // character), so re-tokenizing just that prefix can't fail.
                let good = &remainder[..error.span.start];
                if let Ok(tokens) = lexer::tokenize(good) {
                    push_token_spans(good, &tokens, &mut spans);
                }
                let bad_end = error
                    .span
                    .end
                    .max(error.span.start + 1)
                    .min(remainder.len());
                spans.push((
                    remainder[error.span.start..bad_end].to_string(),
                    Syntax::Plain,
                ));
                offset += bad_end;
            }
        }
    }
    spans
}

fn push_token_spans(text: &str, tokens: &[lexer::Token], spans: &mut Vec<(String, Syntax)>) {
    let mut cursor = 0;
    for token in tokens {
        if token.kind == TokenKind::Eof {
            break;
        }
        if token.span.start > cursor {
            spans.push((text[cursor..token.span.start].to_string(), Syntax::Plain));
        }
        spans.push((token.text.clone(), token.kind.into()));
        cursor = token.span.end;
    }
    if cursor < text.len() {
        spans.push((text[cursor..].to_string(), Syntax::Plain));
    }
}

/// Re-splits `segments` (from `highlighted_spans`) so the byte range
/// overlapping `marker_span` is tagged `true`, for an error-underline render
/// pass — independent of each segment's syntax, so a marker
/// spanning (or landing inside) any token still renders correctly.
#[must_use]
pub fn apply_error_marker(
    segments: Vec<(String, Syntax)>,
    marker_span: Option<Span>,
) -> Vec<(String, Syntax, bool)> {
    let Some(marker_span) = marker_span else {
        return segments.into_iter().map(|(t, s)| (t, s, false)).collect();
    };

    let mut result = Vec::new();
    let mut cursor = 0;
    for (text, syntax) in segments {
        let seg_start = cursor;
        let seg_end = cursor + text.len();
        cursor = seg_end;

        let overlap_start = marker_span.start.max(seg_start);
        let overlap_end = marker_span.end.min(seg_end).max(overlap_start);
        if overlap_start >= overlap_end {
            result.push((text, syntax, false));
            continue;
        }

        let local_start = overlap_start - seg_start;
        let local_end = overlap_end - seg_start;
        if local_start > 0 {
            result.push((text[..local_start].to_string(), syntax, false));
        }
        result.push((text[local_start..local_end].to_string(), syntax, true));
        if local_end < text.len() {
            result.push((text[local_end..].to_string(), syntax, false));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlighted_spans_reconstruct_the_original_text_exactly() {
        let text = "SELECT  id FROM users -- trailing";
        let spans = highlighted_spans(text);
        let reconstructed: String = spans.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(reconstructed, text);
    }

    #[test]
    fn highlighted_spans_color_keyword_string_and_comment() {
        let spans = highlighted_spans("SELECT 'x' -- c");
        assert_eq!(spans[0], ("SELECT".to_string(), Syntax::Keyword));
        assert!(spans
            .iter()
            .any(|(t, syntax)| t == "'x'" && *syntax == Syntax::String));
        assert!(spans
            .iter()
            .any(|(t, syntax)| t == "-- c" && *syntax == Syntax::Comment));
    }

    #[test]
    fn highlighted_spans_only_unstyles_the_bad_character_on_a_lex_error() {
        let text = "SELECT @foo";
        let spans = highlighted_spans(text);
        assert_eq!(spans[0], ("SELECT".to_string(), Syntax::Keyword));
        let reconstructed: String = spans.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(reconstructed, text);
    }

    #[test]
    fn highlighted_spans_resumes_highlighting_after_a_lex_error() {
        let spans = highlighted_spans("@ SELECT");
        assert!(spans
            .iter()
            .any(|(t, syntax)| t == "SELECT" && *syntax == Syntax::Keyword));
    }

    #[test]
    fn apply_error_marker_with_no_marker_leaves_segments_unmarked() {
        let segments = vec![("SELECT".to_string(), Syntax::Keyword)];
        let result = apply_error_marker(segments, None);
        assert_eq!(result, vec![("SELECT".to_string(), Syntax::Keyword, false)]);
    }

    #[test]
    fn apply_error_marker_marks_a_span_fully_inside_one_segment() {
        let segments = vec![("customers".to_string(), Syntax::Plain)];
        let result = apply_error_marker(segments, Some(Span { start: 2, end: 5 }));
        assert_eq!(
            result,
            vec![
                ("cu".to_string(), Syntax::Plain, false),
                ("sto".to_string(), Syntax::Plain, true),
                ("mers".to_string(), Syntax::Plain, false),
            ]
        );
    }

    #[test]
    fn apply_error_marker_marks_a_span_across_multiple_segments() {
        let segments = vec![
            ("SELECT".to_string(), Syntax::Keyword),
            (" ".to_string(), Syntax::Plain),
            ("FROM".to_string(), Syntax::Keyword),
        ];
        // Marks the trailing "T" of SELECT, the space, and the leading "F".
        let result = apply_error_marker(segments, Some(Span { start: 5, end: 8 }));
        assert_eq!(
            result,
            vec![
                ("SELEC".to_string(), Syntax::Keyword, false),
                ("T".to_string(), Syntax::Keyword, true),
                (" ".to_string(), Syntax::Plain, true),
                ("F".to_string(), Syntax::Keyword, true),
                ("ROM".to_string(), Syntax::Keyword, false),
            ]
        );
    }

    #[test]
    fn apply_error_marker_at_exact_segment_boundaries_marks_whole_segment() {
        let segments = vec![
            ("SELECT".to_string(), Syntax::Keyword),
            (" FROM".to_string(), Syntax::Plain),
        ];
        let result = apply_error_marker(segments, Some(Span { start: 0, end: 6 }));
        assert_eq!(
            result,
            vec![
                ("SELECT".to_string(), Syntax::Keyword, true),
                (" FROM".to_string(), Syntax::Plain, false),
            ]
        );
    }

    #[test]
    fn every_token_kind_has_a_syntax() {
        let spans = highlighted_spans("SELECT 1.5, 2 + x FROM \"T\" /* c */");
        let kinds: Vec<Syntax> = spans
            .iter()
            .filter(|(text, _)| !text.trim().is_empty())
            .map(|(_, syntax)| *syntax)
            .collect();
        assert_eq!(
            kinds,
            [
                Syntax::Keyword,
                Syntax::Number,
                Syntax::Operator,
                Syntax::Number,
                Syntax::Operator,
                Syntax::Plain,
                Syntax::Keyword,
                Syntax::Plain,
                Syntax::Comment,
            ]
        );
    }
}
