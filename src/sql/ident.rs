use std::str::FromStr;

use crate::sql::lexer::Keyword;

const fn is_identifier_start(c: char) -> bool {
    c.is_ascii_lowercase() || c == '_'
}

const fn is_identifier_continue(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'
}

/// True if `name` can't be written bare in SQL and needs `"..."` quoting:
/// mixed/upper case, a character outside `[a-z0-9_]`, not starting with a
/// letter or underscore, or colliding with a reserved keyword.
#[must_use]
pub fn needs_quoting(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return true;
    };
    !is_identifier_start(first)
        || !chars.all(is_identifier_continue)
        || Keyword::from_str(name).is_ok()
}

/// Wraps `name` in `"..."` (doubling any internal `"`) only if it needs
/// quoting; otherwise returns it unchanged.
#[must_use]
pub fn quote_identifier(name: &str) -> String {
    if needs_quoting(name) {
        format!("\"{}\"", name.replace('"', "\"\""))
    } else {
        name.to_string()
    }
}

/// A table identifier ready to paste into a query: bare (quoted if needed)
/// for the default `public` schema, schema-qualified otherwise.
#[must_use]
pub fn qualified_table_identifier(schema: &str, table: &str) -> String {
    if schema == "public" {
        quote_identifier(table)
    } else {
        format!("{}.{}", quote_identifier(schema), quote_identifier(table))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_lowercase_names_need_no_quoting() {
        assert!(!needs_quoting("customers"));
        assert!(!needs_quoting("customer_id"));
        assert!(!needs_quoting("_private"));
    }

    #[test]
    fn mixed_case_and_special_characters_need_quoting() {
        assert!(needs_quoting("Customers"));
        assert!(needs_quoting("my table"));
        assert!(needs_quoting("2nd_column"));
        assert!(needs_quoting(""));
    }

    #[test]
    fn reserved_keywords_need_quoting() {
        assert!(needs_quoting("select"));
        assert!(needs_quoting("SELECT"));
        assert!(needs_quoting("order"));
    }

    #[test]
    fn quote_identifier_only_wraps_when_needed() {
        assert_eq!(quote_identifier("customers"), "customers");
        assert_eq!(quote_identifier("Customers"), "\"Customers\"");
        assert_eq!(quote_identifier("select"), "\"select\"");
    }

    #[test]
    fn quote_identifier_doubles_internal_quotes() {
        assert_eq!(quote_identifier("we\"ird"), "\"we\"\"ird\"");
    }

    #[test]
    fn qualified_table_identifier_omits_public_schema() {
        assert_eq!(
            qualified_table_identifier("public", "customers"),
            "customers"
        );
        assert_eq!(
            qualified_table_identifier("reporting", "summary"),
            "reporting.summary"
        );
    }

    #[test]
    fn qualified_table_identifier_quotes_each_segment_as_needed() {
        assert_eq!(
            qualified_table_identifier("My Schema", "Customers"),
            "\"My Schema\".\"Customers\""
        );
    }

    #[test]
    fn digits_are_fine_after_the_first_character_and_dollars_are_quoted() {
        assert_eq!(quote_identifier("col_2"), "col_2");
        assert_eq!(quote_identifier("2col"), "\"2col\"");
        // Postgres allows `$` after the first character, but quoting it
        // too is always safe.
        assert_eq!(quote_identifier("a$b"), "\"a$b\"");
    }
}
