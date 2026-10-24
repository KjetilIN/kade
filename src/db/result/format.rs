//! Text formats for copying and exporting result rows: tab-separated for
//! the clipboard, CSV and JSON for export.

use super::TableCell;

/// A row as tab-separated display values (what "Copy row" copies).
pub fn format_copy_row(row: &[TableCell]) -> String {
    row.iter()
        .map(TableCell::display)
        .collect::<Vec<_>>()
        .join("\t")
}

/// A header line plus every row, tab-separated (what "Copy table" copies).
pub fn format_copy_table(columns: &[String], rows: &[Vec<TableCell>]) -> String {
    let mut lines = Vec::with_capacity(rows.len() + 1);
    lines.push(columns.join("\t"));
    lines.extend(rows.iter().map(|row| format_copy_row(row)));
    lines.join("\n")
}

/// RFC 4180 CSV with CRLF line endings. NULL keeps its display text.
pub fn format_csv(columns: &[String], rows: &[Vec<TableCell>]) -> String {
    let mut lines = Vec::with_capacity(rows.len() + 1);
    lines.push(csv_line(columns.iter().map(String::as_str)));
    lines.extend(
        rows.iter()
            .map(|row| csv_line(row.iter().map(TableCell::display))),
    );
    lines.join("\r\n")
}

fn csv_line<'a>(fields: impl Iterator<Item = &'a str>) -> String {
    fields.map(csv_field).collect::<Vec<_>>().join(",")
}

fn csv_field(value: &str) -> String {
    if value
        .chars()
        .any(|character| matches!(character, ',' | '"' | '\r' | '\n'))
    {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// An array of one object per row, with native JSON types. A repeated
/// column name keeps the last column's value.
pub fn format_json(
    columns: &[String],
    rows: &[Vec<TableCell>],
) -> Result<String, serde_json::Error> {
    let objects = rows
        .iter()
        .map(|row| {
            columns
                .iter()
                .zip(row)
                .map(|(column, cell)| (column.clone(), cell.to_json_value()))
                .collect::<serde_json::Map<_, _>>()
        })
        .collect::<Vec<_>>();
    serde_json::to_string_pretty(&objects)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(names: &[&str]) -> Vec<String> {
        names.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn copy_row_preserves_displayed_null_formatting() {
        let row = vec![TableCell::text("value"), TableCell::null()];
        assert_eq!(format_copy_row(&row), "value\tNULL");
    }

    #[test]
    fn copy_table_includes_headers_and_every_row() {
        let rows = vec![
            vec![TableCell::text("first"), TableCell::integer(1)],
            vec![TableCell::text("second"), TableCell::null()],
        ];

        assert_eq!(
            format_copy_table(&columns(&["name", "count"]), &rows),
            "name\tcount\nfirst\t1\nsecond\tNULL"
        );
    }

    #[test]
    fn copy_table_with_no_rows_is_just_the_header() {
        assert_eq!(format_copy_table(&columns(&["a", "b"]), &[]), "a\tb");
    }

    #[test]
    fn csv_export_quotes_special_fields_and_keeps_null_display() {
        let rows = vec![vec![
            TableCell::text("ordinary"),
            TableCell::text("comma,value"),
            TableCell::text("quote \"value\"\nand line"),
            TableCell::null(),
        ]];

        assert_eq!(
            format_csv(&columns(&["name", "special,header", "note", "optional"]), &rows),
            "name,\"special,header\",note,optional\r\nordinary,\"comma,value\",\"quote \"\"value\"\"\nand line\",NULL"
        );
    }

    #[test]
    fn csv_quotes_carriage_returns() {
        assert_eq!(csv_field("a\rb"), "\"a\rb\"");
        assert_eq!(csv_field(""), "");
    }

    #[test]
    fn json_export_preserves_native_types_and_duplicate_column_policy() {
        let rows = vec![vec![
            TableCell::text("first"),
            TableCell::integer(42),
            TableCell::float(1.5),
            TableCell::boolean(true),
            TableCell::null(),
            TableCell::json(serde_json::json!({"items": [1, 2]})),
            TableCell::text("last"),
        ]];
        let names = columns(&[
            "name", "count", "ratio", "enabled", "missing", "payload", "name",
        ]);

        let json = format_json(&names, &rows).expect("representative values serialize");
        let parsed: serde_json::Value =
            serde_json::from_str(&json).expect("serialized output is valid JSON");

        assert_eq!(
            parsed,
            serde_json::json!([{
                "name": "last",
                "count": 42,
                "ratio": 1.5,
                "enabled": true,
                "missing": null,
                "payload": {"items": [1, 2]}
            }])
        );
    }

    #[test]
    fn json_export_of_no_rows_is_an_empty_array() {
        assert_eq!(
            format_json(&columns(&["a"]), &[]).expect("serializes"),
            "[]"
        );
    }
}
