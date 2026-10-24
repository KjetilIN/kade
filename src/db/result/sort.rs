//! Sorting result rows by a column, and reordering columns.

use std::cmp::Ordering;

use super::{SortValue, TableCell};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirection {
    Ascending,
    Descending,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableSort {
    pub column: usize,
    pub direction: SortDirection,
}

/// Clicking a column header cycles ascending → descending → unsorted;
/// clicking another column starts it ascending.
pub const fn next_sort(current: Option<TableSort>, column: usize) -> Option<TableSort> {
    match current {
        Some(TableSort {
            column: active_column,
            direction: SortDirection::Ascending,
        }) if active_column == column => Some(TableSort {
            column,
            direction: SortDirection::Descending,
        }),
        Some(TableSort {
            column: active_column,
            direction: SortDirection::Descending,
        }) if active_column == column => None,
        _ => Some(TableSort {
            column,
            direction: SortDirection::Ascending,
        }),
    }
}

/// Sorts rows by `sort`. NULLs (and missing cells) stay last in both
/// directions.
pub fn sort_rows(mut rows: Vec<Vec<TableCell>>, sort: Option<TableSort>) -> Vec<Vec<TableCell>> {
    let Some(sort) = sort else {
        return rows;
    };

    rows.sort_by(|left, right| {
        let left = left.get(sort.column).map(|cell| &cell.sort_value);
        let right = right.get(sort.column).map(|cell| &cell.sort_value);
        let ordering = compare_sort_values(left, right);
        let has_null = matches!(left, Some(SortValue::Null) | None)
            || matches!(right, Some(SortValue::Null) | None);
        if sort.direction == SortDirection::Descending && !has_null {
            ordering.reverse()
        } else {
            ordering
        }
    });
    rows
}

fn compare_sort_values(left: Option<&SortValue>, right: Option<&SortValue>) -> Ordering {
    match (left, right) {
        (Some(SortValue::Null) | None, Some(SortValue::Null) | None) => Ordering::Equal,
        (Some(SortValue::Null) | None, _) => Ordering::Greater,
        (_, Some(SortValue::Null) | None) => Ordering::Less,
        (Some(SortValue::Integer(left)), Some(SortValue::Integer(right))) => left.cmp(right),
        (Some(SortValue::Float(left)), Some(SortValue::Float(right))) => left.total_cmp(right),
        (Some(SortValue::Boolean(left)), Some(SortValue::Boolean(right))) => left.cmp(right),
        (Some(SortValue::Text(left)), Some(SortValue::Text(right))) => left.cmp(right),
        (Some(left), Some(right)) => kind_label(left).cmp(kind_label(right)),
    }
}

const fn kind_label(value: &SortValue) -> &str {
    match value {
        SortValue::Null => "",
        SortValue::Integer(_) | SortValue::Float(_) => "number",
        SortValue::Boolean(_) => "boolean",
        SortValue::Text(_) => "text",
    }
}

/// Moves column `source` next to `target` — before it, or after it when
/// `insert_after`. Unknown columns, or `source == target`, leave `order`
/// unchanged.
pub fn reorder_columns(
    mut order: Vec<usize>,
    source: usize,
    target: usize,
    insert_after: bool,
) -> Vec<usize> {
    let Some(source_position) = order.iter().position(|column| *column == source) else {
        return order;
    };
    if source == target || !order.contains(&target) {
        return order;
    }

    order.remove(source_position);
    let Some(target_position) = order.iter().position(|column| *column == target) else {
        return order;
    };
    order.insert(target_position + usize::from(insert_after), source);
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ascending(column: usize) -> TableSort {
        TableSort {
            column,
            direction: SortDirection::Ascending,
        }
    }

    const fn descending(column: usize) -> TableSort {
        TableSort {
            column,
            direction: SortDirection::Descending,
        }
    }

    fn first_column(rows: &[Vec<TableCell>]) -> Vec<&str> {
        rows.iter().map(|row| row[0].display()).collect()
    }

    #[test]
    fn sort_rows_orders_numbers_and_keeps_null_last() {
        let rows = vec![
            vec![TableCell::integer(10)],
            vec![TableCell::null()],
            vec![TableCell::integer(2)],
        ];

        assert_eq!(
            first_column(&sort_rows(rows.clone(), Some(ascending(0)))),
            vec!["2", "10", "NULL"]
        );
        assert_eq!(
            first_column(&sort_rows(rows, Some(descending(0)))),
            vec!["10", "2", "NULL"]
        );
    }

    #[test]
    fn sort_rows_orders_booleans_and_text() {
        let booleans = sort_rows(
            vec![
                vec![TableCell::boolean(true)],
                vec![TableCell::boolean(false)],
            ],
            Some(ascending(0)),
        );
        let text = sort_rows(
            vec![
                vec![TableCell::text("zebra")],
                vec![TableCell::text("apple")],
            ],
            Some(ascending(0)),
        );

        assert_eq!(booleans[0][0].display(), "false");
        assert_eq!(text[0][0].display(), "apple");
    }

    #[test]
    fn sort_rows_orders_floats_including_negatives() {
        let rows = vec![
            vec![TableCell::float(1.5)],
            vec![TableCell::float(-2.0)],
            vec![TableCell::float(0.0)],
        ];
        assert_eq!(
            first_column(&sort_rows(rows, Some(ascending(0)))),
            vec!["-2", "0", "1.5"]
        );
    }

    #[test]
    fn sort_rows_without_a_sort_keeps_the_original_order() {
        let rows = vec![vec![TableCell::integer(2)], vec![TableCell::integer(1)]];
        assert_eq!(first_column(&sort_rows(rows, None)), vec!["2", "1"]);
    }

    #[test]
    fn sort_rows_puts_missing_cells_last_like_nulls() {
        let rows = vec![vec![], vec![TableCell::integer(1)]];
        let sorted = sort_rows(rows, Some(descending(0)));
        assert_eq!(sorted[0][0].display(), "1");
        assert!(sorted[1].is_empty());
    }

    #[test]
    fn mixed_kinds_sort_by_kind_name() {
        let rows = vec![
            vec![TableCell::text("a")],
            vec![TableCell::integer(1)],
            vec![TableCell::boolean(true)],
        ];
        assert_eq!(
            first_column(&sort_rows(rows, Some(ascending(0)))),
            vec!["true", "1", "a"]
        );
    }

    #[test]
    fn next_sort_cycles_through_ascending_descending_and_off() {
        let first = next_sort(None, 1);
        let second = next_sort(first, 1);

        assert_eq!(first, Some(ascending(1)));
        assert_eq!(second, Some(descending(1)));
        assert_eq!(next_sort(second, 1), None);
    }

    #[test]
    fn next_sort_on_another_column_starts_ascending() {
        assert_eq!(next_sort(Some(descending(0)), 2), Some(ascending(2)));
        assert_eq!(next_sort(Some(ascending(0)), 2), Some(ascending(2)));
    }

    #[test]
    fn reorder_columns_moves_source_before_target() {
        assert_eq!(
            reorder_columns(vec![0, 1, 2, 3], 3, 1, false),
            vec![0, 3, 1, 2]
        );
    }

    #[test]
    fn reorder_columns_moves_source_after_target() {
        assert_eq!(
            reorder_columns(vec![0, 1, 2, 3], 0, 2, true),
            vec![1, 2, 0, 3]
        );
    }

    #[test]
    fn reorder_columns_ignores_unknown_or_identical_columns() {
        assert_eq!(reorder_columns(vec![0, 1, 2], 4, 1, false), vec![0, 1, 2]);
        assert_eq!(reorder_columns(vec![0, 1, 2], 1, 4, false), vec![0, 1, 2]);
        assert_eq!(reorder_columns(vec![0, 1, 2], 1, 1, true), vec![0, 1, 2]);
    }
}
