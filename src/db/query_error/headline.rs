//! The one-line headline above a failed query's details.

/// Matches the wording this app used before errors were classified, for
/// the cases that still just show a raw message (no specific category
/// applies, or there's no structured Postgres error to classify at all —
/// e.g. a connection-level failure).
pub fn generic_headline(statement_number: usize, statement_count: usize, detail: &str) -> String {
    if statement_count > 1 {
        format!("Statement {statement_number} failed: {detail}")
    } else {
        format!("Query failed: {detail}")
    }
}

pub fn timeout_headline(statement_number: usize, statement_count: usize, secs: u64) -> String {
    if statement_count > 1 {
        format!("Statement {statement_number} timed out after {secs}s.")
    } else {
        format!("Query timed out after {secs}s.")
    }
}

/// For a specific category: `"Statement N failed — {description}"` in a
/// multi-statement submission (lowercase-first, continuing the dash), or
/// just the description with its first letter capitalized when there's only
/// one statement (no "Statement 1 failed" preamble needed).
pub fn build_headline(
    statement_number: usize,
    statement_count: usize,
    description: &str,
) -> String {
    if statement_count > 1 {
        format!("Statement {statement_number} failed — {description}")
    } else {
        capitalize_first(description)
    }
}

fn capitalize_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_headline_matches_the_original_single_statement_wording() {
        assert_eq!(timeout_headline(1, 1, 30), "Query timed out after 30s.");
    }

    #[test]
    fn timeout_headline_matches_the_original_multi_statement_wording() {
        assert_eq!(
            timeout_headline(2, 2, 30),
            "Statement 2 timed out after 30s."
        );
    }

    #[test]
    fn generic_headlines_name_the_statement_only_in_a_batch() {
        assert_eq!(generic_headline(1, 1, "boom"), "Query failed: boom");
        assert_eq!(generic_headline(2, 3, "boom"), "Statement 2 failed: boom");
    }

    #[test]
    fn specific_headlines_are_capitalised_when_alone() {
        assert_eq!(
            build_headline(1, 1, "column x is gone."),
            "Column x is gone."
        );
        assert_eq!(
            build_headline(2, 2, "column x is gone."),
            "Statement 2 failed — column x is gone."
        );
    }

    #[test]
    fn capitalize_first_handles_empty_and_non_ascii_text() {
        assert_eq!(capitalize_first(""), "");
        assert_eq!(capitalize_first("é ok"), "É ok");
        assert_eq!(capitalize_first("ß"), "SS");
    }
}
