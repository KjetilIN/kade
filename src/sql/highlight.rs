//! SQL syntax-highlighting shared between the live query editor
//! (`components::project::input`) and the classified query-error display
//! (`components::project::error_display`) — both need to render a SQL
//! string as colored token spans, and the error display additionally needs
//! to mark one byte range (the offending token) as an error underline.

use crate::sql::lexer::{self, Span, TokenKind};

pub const DEFAULT_SYNTAX_CLASS: &str = "text-fg";

#[must_use]
pub const fn syntax_class(kind: TokenKind) -> &'static str {
    match kind {
        TokenKind::Keyword(_) => "text-syntax-keyword",
        TokenKind::StringLiteral => "text-syntax-string",
        TokenKind::IntegerLiteral | TokenKind::FloatLiteral => "text-syntax-number",
        TokenKind::Operator(_) | TokenKind::Punctuation(_) => "text-syntax-operator",
        TokenKind::LineComment | TokenKind::BlockComment => "text-syntax-comment",
        TokenKind::Identifier | TokenKind::QuotedIdentifier | TokenKind::Eof => {
            DEFAULT_SYNTAX_CLASS
        }
    }
}

/// Splits `text` into runs that reconstruct it exactly when concatenated,
/// each tagged with a syntax color class from the lexer's token stream.
/// Whitespace between tokens (the lexer doesn't emit tokens for it) is
/// re-inserted from the original text via each token's span. A lex error
/// (an unrecognized character) only un-styles that one character — tokens
/// before and after it keep highlighting, rather than one stray character
/// blanking out the whole query.
#[must_use]
pub fn highlighted_spans(text: &str) -> Vec<(String, &'static str)> {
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
                    DEFAULT_SYNTAX_CLASS,
                ));
                offset += bad_end;
            }
        }
    }
    spans
}

fn push_token_spans(text: &str, tokens: &[lexer::Token], spans: &mut Vec<(String, &'static str)>) {
    let mut cursor = 0;
    for token in tokens {
        if token.kind == TokenKind::Eof {
            break;
        }
        if token.span.start > cursor {
            spans.push((
                text[cursor..token.span.start].to_string(),
                DEFAULT_SYNTAX_CLASS,
            ));
        }
        spans.push((token.text.clone(), syntax_class(token.kind)));
        cursor = token.span.end;
    }
    if cursor < text.len() {
        spans.push((text[cursor..].to_string(), DEFAULT_SYNTAX_CLASS));
    }
}

/// Re-splits `segments` (from `highlighted_spans`) so the byte range
/// overlapping `marker_span` is tagged `true`, for an error-underline render
/// pass — independent of each segment's syntax-color class, so a marker
/// spanning (or landing inside) any token still renders correctly.
#[must_use]
pub fn apply_error_marker(
    segments: Vec<(String, &'static str)>,
    marker_span: Option<Span>,
) -> Vec<(String, &'static str, bool)> {
    let Some(marker_span) = marker_span else {
        return segments.into_iter().map(|(t, c)| (t, c, false)).collect();
    };

    let mut result = Vec::new();
    let mut cursor = 0;
    for (text, class) in segments {
        let seg_start = cursor;
        let seg_end = cursor + text.len();
        cursor = seg_end;

        let overlap_start = marker_span.start.max(seg_start);
        let overlap_end = marker_span.end.min(seg_end).max(overlap_start);
        if overlap_start >= overlap_end {
            result.push((text, class, false));
            continue;
        }

        let local_start = overlap_start - seg_start;
        let local_end = overlap_end - seg_start;
        if local_start > 0 {
            result.push((text[..local_start].to_string(), class, false));
        }
        result.push((text[local_start..local_end].to_string(), class, true));
        if local_end < text.len() {
            result.push((text[local_end..].to_string(), class, false));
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
        assert_eq!(spans[0], ("SELECT".to_string(), "text-syntax-keyword"));
        assert!(spans
            .iter()
            .any(|(t, class)| t == "'x'" && *class == "text-syntax-string"));
        assert!(spans
            .iter()
            .any(|(t, class)| t == "-- c" && *class == "text-syntax-comment"));
    }

    #[test]
    fn highlighted_spans_only_unstyles_the_bad_character_on_a_lex_error() {
        let text = "SELECT @foo";
        let spans = highlighted_spans(text);
        assert_eq!(spans[0], ("SELECT".to_string(), "text-syntax-keyword"));
        let reconstructed: String = spans.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(reconstructed, text);
    }

    #[test]
    fn highlighted_spans_resumes_highlighting_after_a_lex_error() {
        let spans = highlighted_spans("@ SELECT");
        assert!(spans
            .iter()
            .any(|(t, class)| t == "SELECT" && *class == "text-syntax-keyword"));
    }

    #[test]
    fn apply_error_marker_with_no_marker_leaves_segments_unmarked() {
        let segments = vec![("SELECT".to_string(), "text-syntax-keyword")];
        let result = apply_error_marker(segments, None);
        assert_eq!(
            result,
            vec![("SELECT".to_string(), "text-syntax-keyword", false)]
        );
    }

    #[test]
    fn apply_error_marker_marks_a_span_fully_inside_one_segment() {
        let segments = vec![("customers".to_string(), DEFAULT_SYNTAX_CLASS)];
        let result = apply_error_marker(segments, Some(Span { start: 2, end: 5 }));
        assert_eq!(
            result,
            vec![
                ("cu".to_string(), DEFAULT_SYNTAX_CLASS, false),
                ("sto".to_string(), DEFAULT_SYNTAX_CLASS, true),
                ("mers".to_string(), DEFAULT_SYNTAX_CLASS, false),
            ]
        );
    }

    #[test]
    fn apply_error_marker_marks_a_span_across_multiple_segments() {
        let segments = vec![
            ("SELECT".to_string(), "text-syntax-keyword"),
            (" ".to_string(), DEFAULT_SYNTAX_CLASS),
            ("FROM".to_string(), "text-syntax-keyword"),
        ];
        // Marks the trailing "T" of SELECT, the space, and the leading "F".
        let result = apply_error_marker(segments, Some(Span { start: 5, end: 8 }));
        assert_eq!(
            result,
            vec![
                ("SELEC".to_string(), "text-syntax-keyword", false),
                ("T".to_string(), "text-syntax-keyword", true),
                (" ".to_string(), DEFAULT_SYNTAX_CLASS, true),
                ("F".to_string(), "text-syntax-keyword", true),
                ("ROM".to_string(), "text-syntax-keyword", false),
            ]
        );
    }

    #[test]
    fn apply_error_marker_at_exact_segment_boundaries_marks_whole_segment() {
        let segments = vec![
            ("SELECT".to_string(), "text-syntax-keyword"),
            (" FROM".to_string(), DEFAULT_SYNTAX_CLASS),
        ];
        let result = apply_error_marker(segments, Some(Span { start: 0, end: 6 }));
        assert_eq!(
            result,
            vec![
                ("SELECT".to_string(), "text-syntax-keyword", true),
                (" FROM".to_string(), DEFAULT_SYNTAX_CLASS, false),
            ]
        );
    }
}
