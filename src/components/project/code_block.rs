//! A read-only code block with a line-number gutter. SQL gets the same
//! token colors as the query editor, so SQL in an agent reply looks like
//! SQL typed into the composer.

use dioxus::prelude::*;

use crate::sql::highlight::{highlighted_spans, DEFAULT_SYNTAX_CLASS};

/// Whether a fenced block's language tag is SQL.
pub fn is_sql_language(language: &str) -> bool {
    matches!(
        language.trim().to_ascii_lowercase().as_str(),
        "sql" | "postgres" | "postgresql" | "psql" | "pgsql"
    )
}

#[component]
pub fn CodeBlock(code: String, sql: bool) -> Element {
    let code = code.trim_end_matches('\n');
    let line_count = code.lines().count().max(1);
    let spans = if sql {
        highlighted_spans(code)
    } else {
        vec![(code.to_string(), DEFAULT_SYNTAX_CLASS)]
    };
    rsx! {
        div { class: "flex gap-3 overflow-x-auto rounded-lg border border-border bg-bg p-3 font-mono text-xs leading-[1.7]",
            div { class: "select-none text-right text-fg-faint",
                for line in 1..=line_count {
                    div { "{line}" }
                }
            }
            pre { class: "m-0 flex-1 whitespace-pre font-mono",
                for (text , class) in spans {
                    span { class, "{text}" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sql_languages_are_recognised() {
        for language in ["sql", "SQL", " postgresql ", "psql"] {
            assert!(is_sql_language(language), "{language}");
        }
        for language in ["", "rust", "json"] {
            assert!(!is_sql_language(language), "{language}");
        }
    }
}
