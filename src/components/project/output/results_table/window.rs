//! Which rows the results table renders: pages of [`PAGE_SIZE`] rows, and
//! within a page only the rows near the scroll position (virtual
//! scrolling), plus how a single cell is shortened inline.

/// Rows per results page.
pub const PAGE_SIZE: usize = 500;
/// Fixed height of every table row, header included, in px. Virtual
/// scrolling depends on all rows having this height.
pub const ROW_HEIGHT_PX: u16 = 40;
/// Rows rendered at once when a page is longer than this.
const VIRTUAL_WINDOW_ROWS: usize = 30;
/// Extra rows rendered above the first visible one, so a fast scroll
/// doesn't show a gap before the next render.
const VIRTUAL_OVERSCAN_ROWS: usize = 5;
/// Longer values are cut short in the table; the full value opens on click.
const INLINE_CELL_CHARACTER_LIMIT: usize = 160;

pub const fn page_count(row_count: usize) -> usize {
    row_count.div_ceil(PAGE_SIZE)
}

/// `[start, end)` row indexes of `page`, clamped to `row_count`.
pub fn page_window(row_count: usize, page: usize) -> (usize, usize) {
    let start = page.saturating_mul(PAGE_SIZE).min(row_count);
    let end = start.saturating_add(PAGE_SIZE).min(row_count);
    (start, end)
}

/// `[start, end)` indexes, within a page of `row_count` rows, of the rows
/// to render when the body is scrolled `scroll_offset` px.
pub fn virtual_window(row_count: usize, scroll_offset: f64) -> (usize, usize) {
    if row_count <= VIRTUAL_WINDOW_ROWS {
        return (0, row_count);
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let first_visible = (scroll_offset.max(0.0) / f64::from(ROW_HEIGHT_PX)).floor() as usize;
    let start = first_visible
        .saturating_sub(VIRTUAL_OVERSCAN_ROWS)
        .min(row_count.saturating_sub(VIRTUAL_WINDOW_ROWS));
    let end = start.saturating_add(VIRTUAL_WINDOW_ROWS).min(row_count);
    (start, end)
}

/// Height in px of `rows` rows, for the spacers standing in for the rows
/// virtual scrolling skips.
pub fn rows_height(rows: usize) -> usize {
    rows.saturating_mul(usize::from(ROW_HEIGHT_PX))
}

pub fn is_truncated(value: &str) -> bool {
    value.chars().count() > INLINE_CELL_CHARACTER_LIMIT
}

/// `value` cut to the inline limit with a trailing `...`, or unchanged.
pub fn truncate_cell_value(value: &str) -> String {
    if !is_truncated(value) {
        return value.to_string();
    }
    let kept = value
        .chars()
        .take(INLINE_CELL_CHARACTER_LIMIT)
        .collect::<String>();
    format!("{kept}...")
}

/// JSON is pretty-printed in the cell detail view; anything else is shown
/// as-is.
pub fn format_detail_value(value: &str) -> String {
    serde_json::from_str::<serde_json::Value>(value).map_or_else(
        |_| value.to_string(),
        |json| serde_json::to_string_pretty(&json).unwrap_or_else(|_| value.to_string()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_window_limits_rows_to_the_page_size() {
        assert_eq!(page_count(0), 0);
        assert_eq!(page_count(PAGE_SIZE), 1);
        assert_eq!(page_count(PAGE_SIZE + 1), 2);
        assert_eq!(page_window(501, 0), (0, 500));
        assert_eq!(page_window(501, 1), (500, 501));
    }

    #[test]
    fn page_window_past_the_end_is_empty() {
        assert_eq!(page_window(10, 3), (10, 10));
        assert_eq!(page_window(10, usize::MAX), (10, 10));
    }

    #[test]
    fn virtual_window_tracks_scroll_and_keeps_overscan_in_bounds() {
        assert_eq!(virtual_window(20, 0.0), (0, 20));
        assert_eq!(virtual_window(500, 0.0), (0, VIRTUAL_WINDOW_ROWS));
        assert_eq!(
            virtual_window(500, f64::from(ROW_HEIGHT_PX) * 10.0),
            (5, 35)
        );
        assert_eq!(virtual_window(500, f64::MAX), (470, 500));
    }

    #[test]
    fn virtual_window_treats_negative_scroll_as_the_top() {
        assert_eq!(virtual_window(500, -120.0), (0, VIRTUAL_WINDOW_ROWS));
    }

    #[test]
    fn rows_height_is_rows_times_row_height() {
        assert_eq!(rows_height(0), 0);
        assert_eq!(rows_height(3), 120);
    }

    #[test]
    fn long_values_are_truncated_at_the_inline_limit() {
        let value = "x".repeat(INLINE_CELL_CHARACTER_LIMIT + 1);

        assert!(is_truncated(&value));
        assert_eq!(
            truncate_cell_value(&value),
            format!("{}...", "x".repeat(INLINE_CELL_CHARACTER_LIMIT))
        );
    }

    #[test]
    fn values_at_the_limit_are_kept_whole() {
        let value = "x".repeat(INLINE_CELL_CHARACTER_LIMIT);
        assert!(!is_truncated(&value));
        assert_eq!(truncate_cell_value(&value), value);
    }

    #[test]
    fn truncation_counts_characters_not_bytes() {
        let value = "æ".repeat(INLINE_CELL_CHARACTER_LIMIT);
        assert!(!is_truncated(&value));
    }

    #[test]
    fn json_detail_values_are_pretty_printed() {
        assert_eq!(
            format_detail_value(r#"{"name":"Kade","items":[1,2]}"#),
            "{\n  \"name\": \"Kade\",\n  \"items\": [\n    1,\n    2\n  ]\n}"
        );
    }

    #[test]
    fn non_json_detail_values_are_unchanged() {
        assert_eq!(format_detail_value("plain text"), "plain text");
    }
}
