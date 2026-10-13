//! Keyword/function suggestion engine for the query editor (#80). The
//! "word being completed" extraction assumes the cursor is at the end of
//! the text — like #107's tab-width indent and #85's click-to-insert,
//! Dioxus desktop has no Rust-side access to the textarea's caret position
//! (only reachable via a `document::eval` JS round-trip, not used anywhere
//! else in this app).

/// Common Postgres built-in function names, independent of the lexer's
/// grammar-scoped `Keyword` enum (autocomplete suggests words the parser
/// doesn't necessarily support yet, e.g. `JOIN`).
const FUNCTIONS: &[&str] = &[
    "COUNT", "SUM", "AVG", "MIN", "MAX", "NOW", "COALESCE", "LENGTH", "LOWER", "UPPER", "ROUND",
    "CAST",
];

const KEYWORDS: &[&str] = &[
    "SELECT", "FROM", "WHERE", "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE", "AND", "OR",
    "NOT", "NULL", "ORDER", "BY", "LIMIT", "AS", "JOIN", "INNER", "LEFT", "RIGHT", "OUTER", "ON",
    "GROUP", "HAVING", "DISTINCT", "UNION",
];

/// The trailing run of alphabetic characters at the end of `text` — the
/// word currently being completed.
#[must_use]
pub fn current_word(text: &str) -> &str {
    let mut start = text.len();
    for (idx, ch) in text.char_indices().rev() {
        if ch.is_alphabetic() {
            start = idx;
        } else {
            break;
        }
    }
    &text[start..]
}

fn matches_prefix(candidate: &str, partial: &str) -> bool {
    candidate.len() >= partial.len() && candidate[..partial.len()].eq_ignore_ascii_case(partial)
}

/// Case-insensitive prefix match against `KEYWORDS` and `FUNCTIONS`, only
/// once at least one alphabetic character has been typed.
#[must_use]
pub fn keyword_and_function_suggestions(partial: &str) -> Vec<&'static str> {
    if partial.is_empty() || !partial.chars().all(|c| c.is_ascii_alphabetic()) {
        return Vec::new();
    }
    KEYWORDS
        .iter()
        .chain(FUNCTIONS)
        .copied()
        .filter(|candidate| matches_prefix(candidate, partial))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_word_extracts_trailing_alphabetic_run() {
        assert_eq!(current_word("SELECT * FROM cu"), "cu");
        assert_eq!(current_word("SELECT "), "");
        assert_eq!(current_word(""), "");
        assert_eq!(current_word("sel"), "sel");
        assert_eq!(current_word("id = 1"), "");
        assert_eq!(current_word("customers.i"), "i");
    }

    #[test]
    fn keyword_suggestions_match_case_insensitive_prefix() {
        let suggestions = keyword_and_function_suggestions("sel");
        assert!(suggestions.contains(&"SELECT"));
        let suggestions = keyword_and_function_suggestions("SEL");
        assert!(suggestions.contains(&"SELECT"));
    }

    #[test]
    fn keyword_suggestions_include_functions() {
        assert!(keyword_and_function_suggestions("cou").contains(&"COUNT"));
    }

    #[test]
    fn keyword_suggestions_empty_for_empty_or_no_match() {
        assert!(keyword_and_function_suggestions("").is_empty());
        assert!(keyword_and_function_suggestions("zzz").is_empty());
    }

    #[test]
    fn keyword_suggestions_empty_for_non_alphabetic_partial() {
        assert!(keyword_and_function_suggestions("1x").is_empty());
    }
}
