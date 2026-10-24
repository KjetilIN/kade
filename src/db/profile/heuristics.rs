//! Guessing what a column holds from its name and type: unique-looking
//! names, amounts that shouldn't go negative, dates that should be in the
//! past, status-like categories.

use crate::db::schema::{ColumnInfo, TableInfo};

/// Column names that suggest values should be unique.
const UNIQUE_LOOKING: [&str; 6] = ["email", "username", "slug", "sku", "handle", "login"];
/// Words in a number column's name that say it shouldn't go negative.
const AMOUNT_WORDS: [&str; 8] = [
    "amount", "price", "total", "quantity", "qty", "cost", "fee", "subtotal",
];
/// Words in a date column's name that say it may lie ahead (a due date),
/// so values in the future aren't a problem.
const FUTURE_WORDS: [&str; 10] = [
    "expire",
    "expires",
    "expiry",
    "due",
    "scheduled",
    "expected",
    "estimated",
    "deadline",
    "until",
    "eta",
];
/// Text column names that hold a small set of values, like a status.
const CATEGORY_NAMES: [&str; 8] = [
    "status", "state", "type", "kind", "method", "carrier", "currency", "role",
];
/// Name endings that mark a status-like text column.
const CATEGORY_SUFFIXES: [&str; 4] = ["_status", "_type", "_kind", "_method"];

/// Whether `column`'s name suggests its values should be unique.
/// `code` only on its own: `zip_code`, `country_code` and the like repeat
/// by nature.
pub fn looks_unique(column: &str) -> bool {
    let column = column.to_ascii_lowercase();
    column == "code"
        || UNIQUE_LOOKING
            .iter()
            .any(|word| column == *word || column.ends_with(&format!("_{word}")))
}

fn name_words(column: &str) -> Vec<String> {
    column
        .to_ascii_lowercase()
        .split(['_', ' '])
        .map(str::to_string)
        .collect()
}

fn is_numeric(data_type: &str) -> bool {
    matches!(
        data_type,
        "smallint" | "integer" | "bigint" | "numeric" | "real" | "double precision" | "money"
    )
}

pub fn is_temporal(data_type: &str) -> bool {
    data_type.starts_with("timestamp") || data_type == "date"
}

pub fn is_text(data_type: &str) -> bool {
    matches!(
        data_type,
        "text" | "character varying" | "character" | "citext"
    )
}

/// A number column whose name says it's an amount, price or quantity.
pub fn amount_like(table: &TableInfo, column: &ColumnInfo) -> bool {
    is_numeric(&column.data_type)
        && !column.is_primary_key
        && !table.is_foreign_key_column(&column.name)
        && name_words(&column.name)
            .iter()
            .any(|word| AMOUNT_WORDS.contains(&word.as_str()))
}

/// A date column whose values should all be in the past.
pub fn past_only(column: &ColumnInfo) -> bool {
    is_temporal(&column.data_type)
        && !name_words(&column.name)
            .iter()
            .any(|word| FUTURE_WORDS.contains(&word.as_str()))
}

/// A column holding a small set of values, like a status or an enum.
pub fn status_like(column: &ColumnInfo) -> bool {
    if column.is_primary_key {
        return false;
    }
    let name = column.name.to_ascii_lowercase();
    column.data_type == "USER-DEFINED"
        || (is_text(&column.data_type)
            && (CATEGORY_NAMES.contains(&name.as_str())
                || CATEGORY_SUFFIXES
                    .iter()
                    .any(|suffix| name.ends_with(suffix))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::test_support::table;

    fn column(name: &str, data_type: &str) -> ColumnInfo {
        ColumnInfo {
            name: name.into(),
            data_type: data_type.into(),
            is_primary_key: false,
        }
    }

    #[test]
    fn only_identifier_like_names_look_unique() {
        for name in ["email", "Work_Email", "slug", "product_sku", "code"] {
            assert!(looks_unique(name), "{name}");
        }
        for name in [
            "zip_code",
            "country_code",
            "postal_code",
            "bio",
            "emails_sent",
        ] {
            assert!(!looks_unique(name), "{name}");
        }
    }

    #[test]
    fn columns_are_classified_by_type_and_name() {
        let orders = table(
            "orders",
            &["id", "customer_id"],
            &[("customer_id", "customers")],
        );
        assert!(amount_like(&orders, &column("total_amount", "numeric")));
        assert!(amount_like(&orders, &column("quantity", "integer")));
        assert!(!amount_like(&orders, &column("rating", "smallint")));
        assert!(!amount_like(&orders, &column("total_label", "text")));
        assert!(!amount_like(&orders, &orders.columns[1]));
        assert!(past_only(&column("created_at", "timestamp with time zone")));
        assert!(past_only(&column("birth_date", "date")));
        assert!(!past_only(&column(
            "expires_at",
            "timestamp without time zone"
        )));
        assert!(!past_only(&column("due_date", "date")));
        assert!(status_like(&column("status", "USER-DEFINED")));
        assert!(status_like(&column("method", "text")));
        assert!(status_like(&column("payment_type", "character varying")));
        assert!(!status_like(&column("description", "text")));
        assert!(!status_like(&column("state_id", "bigint")));
    }

    #[test]
    fn primary_keys_are_never_status_like() {
        let mut status = column("status", "text");
        status.is_primary_key = true;
        assert!(!status_like(&status));
    }

    #[test]
    fn future_words_match_whole_words_only() {
        assert!(!past_only(&column("expiry_date", "date")));
        assert!(past_only(&column("dueling_at", "date")));
    }

    #[test]
    fn types_are_recognised() {
        assert!(is_numeric("double precision"));
        assert!(!is_numeric("text"));
        assert!(is_temporal("timestamp without time zone"));
        assert!(!is_temporal("time"));
        assert!(is_text("citext"));
        assert!(!is_text("json"));
    }
}
