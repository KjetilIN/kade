// Keyword/function suggestion engine for the query editor (#80), extended
// with schema-aware table/column suggestions (#81). The "word being
// completed" extraction assumes the cursor is at the end of the text —
// like #107's tab-width indent and #85's click-to-insert, Dioxus desktop
// has no Rust-side access to the textarea's caret position (only reachable
// via a `document::eval` JS round-trip).

/// Common Postgres built-in function names, independent of the lexer's
/// grammar-scoped `Keyword` enum (autocomplete suggests words the parser
/// doesn't necessarily support yet, e.g. `JOIN`).
use crate::db::schema::SchemaSnapshot;
use crate::sql::highlight::Syntax;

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

/// Whether `candidate` starts with `partial`, ignoring ASCII case. A
/// prefix that would end inside a multibyte character doesn't match.
fn matches_prefix(candidate: &str, partial: &str) -> bool {
    candidate
        .get(..partial.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(partial))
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

/// Where in a statement the word being completed sits — determines whether
/// schema-aware suggestions (#81) prioritize table names or a specific
/// table's column names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SuggestionContext {
    Table,
    Column { table: Option<String> },
    General,
}

const fn introduces_table_context(keyword: crate::sql::lexer::Keyword) -> bool {
    use crate::sql::lexer::Keyword;
    matches!(keyword, Keyword::From | Keyword::Into | Keyword::Update)
}

/// Tokenizes `text_before_word` (everything before the word currently being
/// completed) and inspects the last keyword to decide what kind of
/// suggestion applies. `JOIN`/`GROUP`/etc. aren't in the lexer's `Keyword`
/// enum (it's scoped to what the parser supports), so context detection is
/// necessarily limited to the keywords the lexer actually recognizes.
#[must_use]
pub fn detect_context(text_before_word: &str) -> SuggestionContext {
    use crate::sql::lexer::{self, Keyword, TokenKind};

    let Ok(tokens) = lexer::tokenize(text_before_word) else {
        return SuggestionContext::General;
    };

    let mut last_keyword: Option<Keyword> = None;
    // Once set, this persists across later keywords (SET, WHERE, ...) —
    // only a *new* table-introducing keyword (a second FROM/JOIN) clears it,
    // so a table referenced earlier in the statement is still known while
    // completing a column name later in it.
    let mut referenced_table: Option<String> = None;
    for token in &tokens {
        match token.kind {
            TokenKind::Keyword(keyword) => {
                if introduces_table_context(keyword) {
                    referenced_table = None;
                }
                last_keyword = Some(keyword);
            }
            TokenKind::Identifier | TokenKind::QuotedIdentifier
                if last_keyword.is_some_and(introduces_table_context)
                    && referenced_table.is_none() =>
            {
                referenced_table = Some(token.text.clone());
            }
            _ => {}
        }
    }

    match last_keyword {
        Some(keyword) if introduces_table_context(keyword) => SuggestionContext::Table,
        _ if referenced_table.is_some() => SuggestionContext::Column {
            table: referenced_table,
        },
        _ => SuggestionContext::General,
    }
}

fn table_names(schema: &SchemaSnapshot) -> Vec<String> {
    schema.tables().map(|(_, t)| t.name.clone()).collect()
}

fn column_names(schema: &SchemaSnapshot, table: Option<&str>) -> Vec<String> {
    schema
        .tables()
        .filter(|(_, t)| table.is_none_or(|name| t.name.eq_ignore_ascii_case(name)))
        .flat_map(|(_, t)| t.columns.iter().map(|c| c.name.clone()))
        .collect()
}

/// How a suggestion would be highlighted once accepted and lexed in the
/// editor — keywords as keywords; everything else (functions, table/column
/// names) as an identifier, since there's no distinct function-call
/// highlighting yet.
#[must_use]
pub fn suggestion_syntax(suggestion: &str) -> Syntax {
    if KEYWORDS.iter().any(|k| k.eq_ignore_ascii_case(suggestion)) {
        Syntax::Keyword
    } else {
        Syntax::Plain
    }
}

/// The combined suggestion list for the text typed so far: schema-aware
/// table/column names (when a schema is available and the context calls for
/// them) ranked before the generic keyword/function list, which is always
/// appended as a fallback. Recomputed fresh from `schema` on every call, so
/// a refreshed schema cache is reflected on the very next keystroke with no
/// extra caching needed.
#[must_use]
pub fn suggestions(text: &str, schema: Option<&SchemaSnapshot>) -> Vec<String> {
    let word = current_word(text);
    let generic = keyword_and_function_suggestions(word);

    let Some(schema) = schema else {
        return generic.into_iter().map(str::to_string).collect();
    };

    let before_word = &text[..text.len() - word.len()];
    let context = detect_context(before_word);
    let schema_matches: Vec<String> = match context {
        SuggestionContext::Table => table_names(schema)
            .into_iter()
            .filter(|name| !word.is_empty() && matches_prefix(name, word))
            .collect(),
        SuggestionContext::Column { table } => column_names(schema, table.as_deref())
            .into_iter()
            .filter(|name| !word.is_empty() && matches_prefix(name, word))
            .collect(),
        SuggestionContext::General => Vec::new(),
    };

    schema_matches
        .into_iter()
        .chain(generic.into_iter().map(str::to_string))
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
    fn suggestions_highlight_keywords_and_leave_everything_else_plain() {
        assert_eq!(suggestion_syntax("SELECT"), Syntax::Keyword);
        assert_eq!(suggestion_syntax("select"), Syntax::Keyword);
        assert_eq!(suggestion_syntax("COUNT"), Syntax::Plain);
        assert_eq!(suggestion_syntax("customers"), Syntax::Plain);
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

    use crate::db::schema::{ColumnInfo, SchemaInfo, SchemaSnapshot, TableInfo};

    fn sample_schema() -> SchemaSnapshot {
        SchemaSnapshot {
            schemas: vec![SchemaInfo {
                name: "public".to_string(),
                tables: vec![
                    TableInfo {
                        name: "customers".to_string(),
                        columns: vec![
                            ColumnInfo {
                                name: "id".to_string(),
                                data_type: "integer".to_string(),
                                is_primary_key: true,
                            },
                            ColumnInfo {
                                name: "email".to_string(),
                                data_type: "text".to_string(),
                                is_primary_key: false,
                            },
                        ],
                        approx_row_count: None,
                        foreign_keys: Vec::new(),
                    },
                    TableInfo {
                        name: "orders".to_string(),
                        columns: vec![ColumnInfo {
                            name: "customer_id".to_string(),
                            data_type: "integer".to_string(),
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
    fn detect_context_after_from_is_table() {
        assert_eq!(detect_context("SELECT * FROM "), SuggestionContext::Table);
    }

    #[test]
    fn detect_context_after_update_is_table() {
        assert_eq!(detect_context("UPDATE "), SuggestionContext::Table);
    }

    #[test]
    fn detect_context_in_where_after_a_table_is_column() {
        assert_eq!(
            detect_context("UPDATE users SET x = 1 WHERE "),
            SuggestionContext::Column {
                table: Some("users".to_string())
            }
        );
    }

    #[test]
    fn detect_context_with_no_table_reference_is_general() {
        assert_eq!(detect_context("SELECT "), SuggestionContext::General);
    }

    #[test]
    fn suggestions_prioritizes_table_names_after_from() {
        let schema = sample_schema();
        let result = suggestions("SELECT * FROM cu", Some(&schema));
        assert_eq!(result.first(), Some(&"customers".to_string()));
    }

    #[test]
    fn suggestions_prioritizes_column_names_for_the_referenced_table() {
        let schema = sample_schema();
        let result = suggestions("UPDATE customers SET em", Some(&schema));
        assert_eq!(result.first(), Some(&"email".to_string()));
    }

    #[test]
    fn suggestions_falls_back_to_keywords_without_a_schema() {
        let result = suggestions("SELECT * FROM cu", None);
        assert!(result
            .iter()
            .all(|s| KEYWORDS.contains(&s.as_str()) || FUNCTIONS.contains(&s.as_str())));
    }

    #[test]
    fn suggestions_falls_back_to_keywords_when_general_context() {
        let schema = sample_schema();
        let result = suggestions("sel", Some(&schema));
        assert_eq!(result.first(), Some(&"SELECT".to_string()));
    }

    #[test]
    fn a_prefix_ending_inside_a_multibyte_character_does_not_match() {
        // Regression: this used to slice "aæb" at byte 2, inside "æ", and
        // panic.
        let mut schema = sample_schema();
        schema.schemas[0].tables[0].name = "aæb".to_string();
        let result = suggestions("SELECT * FROM ab", Some(&schema));
        assert!(!result.contains(&"aæb".to_string()));
        assert!(matches_prefix("aæb", "aæ"));
        assert!(!matches_prefix("aæb", "ab"));
    }

    #[test]
    fn an_empty_word_suggests_no_schema_names() {
        let schema = sample_schema();
        assert!(suggestions("SELECT * FROM ", Some(&schema)).is_empty());
    }

    #[test]
    fn current_word_counts_unicode_letters() {
        assert_eq!(current_word("SELECT * FROM blåbær"), "blåbær");
    }
}
