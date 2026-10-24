//! Query results as the model sees them: tab-separated text with a header
//! line, using the results table's cell formatting.

use std::fmt::Write as _;

use sqlx::postgres::PgRow;

use crate::db::result::{QueryOutput, TableCell};

/// Cells longer than this are cut in what the model sees.
const MAX_CELL_CHARS: usize = 200;

/// Formats up to `max_rows` of `rows`. The bool says whether rows were
/// dropped.
pub fn format_rows(rows: &[PgRow], max_rows: usize) -> (String, bool) {
    match QueryOutput::from_rows(&rows[..rows.len().min(max_rows)]) {
        QueryOutput::Table {
            columns,
            rows: cells,
        } => format_table(&columns, &cells, rows.len(), max_rows),
        QueryOutput::Message(message) => (message, false),
        QueryOutput::Error(_) => unreachable!("from_rows never produces an error"),
    }
}

/// `cells` (the first `max_rows` of `total_rows` rows) as a header line
/// plus one tab-separated line per row, with a note when rows were dropped.
fn format_table(
    columns: &[String],
    cells: &[Vec<TableCell>],
    total_rows: usize,
    max_rows: usize,
) -> (String, bool) {
    let mut text = columns.join("\t");
    for row in cells {
        text.push('\n');
        let line: Vec<_> = row
            .iter()
            .map(|cell| truncate_cell(cell.display()))
            .collect();
        text.push_str(&line.join("\t"));
    }
    let truncated = total_rows > max_rows;
    if truncated {
        let _ = write!(text, "\n(showing {max_rows} of {total_rows} rows)");
    }
    (text, truncated)
}

/// Flattens tabs and newlines (they'd break the table) and cuts long values.
fn truncate_cell(value: &str) -> String {
    let value = value.replace(['\t', '\n'], " ");
    match value.char_indices().nth(MAX_CELL_CHARS) {
        Some((cut, _)) => format!("{}...", &value[..cut]),
        None => value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(names: &[&str]) -> Vec<String> {
        names.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn long_cells_are_cut_and_flattened() {
        assert_eq!(truncate_cell("a\tb\nc"), "a b c");
        let long = "x".repeat(MAX_CELL_CHARS + 5);
        assert_eq!(
            truncate_cell(&long),
            format!("{}...", "x".repeat(MAX_CELL_CHARS))
        );
    }

    #[test]
    fn cells_at_the_limit_are_kept_whole() {
        let exact = "é".repeat(MAX_CELL_CHARS);
        assert_eq!(truncate_cell(&exact), exact);
    }

    #[test]
    fn a_table_is_a_header_then_one_line_per_row() {
        let cells = vec![
            vec![TableCell::integer(1), TableCell::text("a")],
            vec![TableCell::integer(2), TableCell::null()],
        ];
        assert_eq!(
            format_table(&columns(&["id", "name"]), &cells, 2, 50),
            ("id\tname\n1\ta\n2\tNULL".to_string(), false)
        );
    }

    #[test]
    fn dropped_rows_are_noted() {
        let cells = vec![vec![TableCell::integer(1)]];
        let (text, truncated) = format_table(&columns(&["id"]), &cells, 7, 1);
        assert!(truncated);
        assert_eq!(text, "id\n1\n(showing 1 of 7 rows)");
    }

    #[test]
    fn no_rows_is_a_message() {
        assert_eq!(
            format_rows(&[], 10),
            ("Query returned no rows.".to_string(), false)
        );
    }
}
