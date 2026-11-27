//! A query's result as the app shows it: rows decoded from Postgres into
//! display cells, plus sorting and the copy/export formats built on them.

mod format;
mod sort;

pub use format::{format_copy_row, format_copy_table, format_csv, format_json};
pub use sort::{next_sort, reorder_columns, sort_rows, SortDirection, TableSort};

use sqlx::{Column, Row};

use crate::db::query_error::ClassifiedQueryError;

#[derive(Debug, Clone, PartialEq)]
pub enum QueryOutput {
    Message(String),
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<TableCell>>,
    },
    Error(ClassifiedQueryError),
}

impl QueryOutput {
    pub fn message(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }

    pub fn from_rows(rows: &[sqlx::postgres::PgRow]) -> Self {
        let Some(first_row) = rows.first() else {
            return Self::message("Query returned no rows.");
        };

        let columns = first_row
            .columns()
            .iter()
            .map(|column| column.name().to_string())
            .collect::<Vec<_>>();
        let rows = rows
            .iter()
            .map(|row| {
                (0..row.columns().len())
                    .map(|index| decode_cell(row, index))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();

        Self::Table { columns, rows }
    }

    /// `rows` under `columns`, as a table even when there are no rows: the
    /// columns come from the statement, not the first row.
    pub fn from_columns_and_rows(columns: Vec<String>, rows: &[sqlx::postgres::PgRow]) -> Self {
        Self::Table {
            columns,
            rows: rows
                .iter()
                .map(|row| {
                    (0..row.columns().len())
                        .map(|index| decode_cell(row, index))
                        .collect()
                })
                .collect(),
        }
    }

    /// Number of columns in a table result; 0 for messages and errors.
    pub const fn column_count(&self) -> usize {
        match self {
            Self::Message(_) | Self::Error(_) => 0,
            Self::Table { columns, .. } => columns.len(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryStats {
    pub row_count: usize,
    pub elapsed_ms: u128,
    /// Number of statements run for this submission (#78). 1 for the
    /// common single-statement case, which keeps the existing "N rows"
    /// wording; a multi-statement submission shows "N statements" instead.
    pub statement_count: usize,
}

/// What a cell of a type kade can't decode (e.g. `numeric`, `date`) shows.
pub const UNSUPPORTED_VALUE: &str = "<unsupported value>";

/// One decoded value: its display text, plus what it sorts and exports as.
#[derive(Debug, Clone, PartialEq)]
pub struct TableCell {
    display: String,
    sort_value: SortValue,
    json_value: Option<serde_json::Value>,
}

/// What a cell sorts by. Values of different kinds compare by kind name.
#[derive(Debug, Clone, PartialEq)]
enum SortValue {
    Null,
    Integer(i64),
    Float(f64),
    Boolean(bool),
    Text(String),
}

impl TableCell {
    pub fn text(value: impl Into<String>) -> Self {
        let display = value.into();
        Self {
            sort_value: SortValue::Text(display.clone()),
            display,
            json_value: None,
        }
    }

    pub fn json(value: serde_json::Value) -> Self {
        let display = value.to_string();
        Self {
            sort_value: SortValue::Text(display.clone()),
            display,
            json_value: Some(value),
        }
    }

    pub fn boolean(value: bool) -> Self {
        Self {
            display: value.to_string(),
            sort_value: SortValue::Boolean(value),
            json_value: None,
        }
    }

    pub fn integer(value: i64) -> Self {
        Self {
            display: value.to_string(),
            sort_value: SortValue::Integer(value),
            json_value: None,
        }
    }

    pub fn float(value: f64) -> Self {
        Self {
            display: value.to_string(),
            sort_value: SortValue::Float(value),
            json_value: None,
        }
    }

    pub fn null() -> Self {
        Self {
            display: "NULL".to_string(),
            sort_value: SortValue::Null,
            json_value: None,
        }
    }

    /// The value as shown in the results table — also what the agent's
    /// query tool sends the model, so both see the same formatting.
    pub fn display(&self) -> &str {
        &self.display
    }

    /// The value as a number, for charts: integers, finite floats, and
    /// text that reads as one. NaN and infinity have no place on a chart.
    pub fn number(&self) -> Option<f64> {
        match &self.sort_value {
            #[allow(clippy::cast_precision_loss)]
            SortValue::Integer(value) => Some(*value as f64),
            SortValue::Float(value) => Some(*value).filter(|value| value.is_finite()),
            SortValue::Text(text) => text
                .trim()
                .parse()
                .ok()
                .filter(|value: &f64| value.is_finite()),
            SortValue::Null | SortValue::Boolean(_) => None,
        }
    }

    fn to_json_value(&self) -> serde_json::Value {
        if let Some(value) = &self.json_value {
            return value.clone();
        }
        match &self.sort_value {
            SortValue::Null => serde_json::Value::Null,
            SortValue::Integer(value) => serde_json::Value::from(*value),
            SortValue::Float(value) => serde_json::Number::from_f64(*value).map_or_else(
                || serde_json::Value::String(self.display.clone()),
                serde_json::Value::Number,
            ),
            SortValue::Boolean(value) => serde_json::Value::from(*value),
            SortValue::Text(_) => serde_json::Value::String(self.display.clone()),
        }
    }
}

/// Decodes column `index` of `row`, trying the Postgres types kade knows in
/// turn. Anything else shows as `<unsupported value>`.
fn decode_cell(row: &sqlx::postgres::PgRow, index: usize) -> TableCell {
    if let Ok(value) = row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>(index) {
        return display_or_null(value);
    }
    if let Ok(value) = row.try_get::<Option<chrono::NaiveDateTime>, _>(index) {
        return display_or_null(value);
    }
    if let Ok(value) = row.try_get::<Option<serde_json::Value>, _>(index) {
        return value.map_or_else(TableCell::null, TableCell::json);
    }
    if let Ok(value) = row.try_get::<Option<String>, _>(index) {
        return value.map_or_else(TableCell::null, TableCell::text);
    }
    if let Ok(value) = row.try_get::<Option<bool>, _>(index) {
        return value.map_or_else(TableCell::null, TableCell::boolean);
    }
    if let Ok(value) = row.try_get::<Option<i16>, _>(index) {
        return value.map_or_else(TableCell::null, |value| {
            TableCell::integer(i64::from(value))
        });
    }
    if let Ok(value) = row.try_get::<Option<i32>, _>(index) {
        return value.map_or_else(TableCell::null, |value| {
            TableCell::integer(i64::from(value))
        });
    }
    if let Ok(value) = row.try_get::<Option<i64>, _>(index) {
        return value.map_or_else(TableCell::null, TableCell::integer);
    }
    if let Ok(value) = row.try_get::<Option<f32>, _>(index) {
        return value.map_or_else(TableCell::null, |value| TableCell::float(f64::from(value)));
    }
    if let Ok(value) = row.try_get::<Option<f64>, _>(index) {
        return value.map_or_else(TableCell::null, TableCell::float);
    }
    if let Ok(value) = row.try_get::<Option<Vec<u8>>, _>(index) {
        return value.map_or_else(TableCell::null, |value| {
            TableCell::text(format!("{value:?}"))
        });
    }

    TableCell::text(UNSUPPORTED_VALUE)
}

fn display_or_null<T: std::fmt::Display>(value: Option<T>) -> TableCell {
    value.map_or_else(TableCell::null, |value| TableCell::text(value.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_from_numeric_and_numeric_looking_cells() {
        assert_eq!(TableCell::integer(42).number(), Some(42.0));
        assert_eq!(TableCell::float(1.5).number(), Some(1.5));
        assert_eq!(TableCell::text(" 12.25 ").number(), Some(12.25));
        assert_eq!(TableCell::text("Books").number(), None);
        assert_eq!(TableCell::text("NaN").number(), None);
        assert_eq!(TableCell::float(f64::NAN).number(), None);
        assert_eq!(TableCell::float(f64::INFINITY).number(), None);
        assert_eq!(TableCell::float(f64::NEG_INFINITY).number(), None);
        assert_eq!(TableCell::null().number(), None);
        assert_eq!(TableCell::boolean(true).number(), None);
    }

    #[test]
    fn display_or_null_none_is_null() {
        assert_eq!(display_or_null::<i32>(None).display, "NULL");
        assert_eq!(display_or_null::<String>(None).display, "NULL");
    }

    #[test]
    fn display_or_null_formats_some_values() {
        assert_eq!(display_or_null(Some(42_i64)).display, "42");
        assert_eq!(display_or_null(Some(1.5_f64)).display, "1.5");
        assert_eq!(display_or_null(Some(true)).display, "true");
        assert_eq!(display_or_null(Some("text".to_string())).display, "text");
    }

    #[test]
    fn display_or_null_keeps_empty_string_distinct_from_null() {
        assert_eq!(display_or_null(Some(String::new())).display, "");
    }

    #[test]
    fn column_count_is_zero_for_messages_and_errors() {
        assert_eq!(QueryOutput::message("hi").column_count(), 0);
        let table = QueryOutput::Table {
            columns: vec!["a".into(), "b".into()],
            rows: vec![],
        };
        assert_eq!(table.column_count(), 2);
    }

    #[test]
    fn json_values_of_each_kind() {
        assert_eq!(TableCell::null().to_json_value(), serde_json::Value::Null);
        assert_eq!(TableCell::integer(3).to_json_value(), serde_json::json!(3));
        assert_eq!(
            TableCell::boolean(false).to_json_value(),
            serde_json::json!(false)
        );
        assert_eq!(TableCell::text("x").to_json_value(), serde_json::json!("x"));
        assert_eq!(
            TableCell::json(serde_json::json!({"a": 1})).to_json_value(),
            serde_json::json!({"a": 1})
        );
    }

    #[test]
    fn non_finite_floats_export_as_their_display_text() {
        assert_eq!(
            TableCell::float(f64::NAN).to_json_value(),
            serde_json::json!("NaN")
        );
        assert_eq!(
            TableCell::float(2.5).to_json_value(),
            serde_json::json!(2.5)
        );
    }
}
