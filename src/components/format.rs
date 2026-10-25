//! Numbers and amounts as the UI shows them.

/// Formats an approximate row count for display (always prefixed `~` since
/// `pg_class.reltuples` is a planner estimate, not an exact count even for
/// small tables). Negative input (shouldn't happen — the query already
/// clamps it) is treated as zero rather than panicking. The `as f64` below
/// loses precision above 2^53, which is irrelevant for a one-decimal
/// "~1.2M rows"-style display.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn format_row_estimate(count: i64) -> String {
    let count = count.max(0);
    if count < 1_000 {
        format!("~{count} rows")
    } else if count < 1_000_000 {
        format!("~{:.1}k rows", count as f64 / 1_000.0)
    } else {
        format!("~{:.1}M rows", count as f64 / 1_000_000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_row_estimate_under_a_thousand_is_exact() {
        assert_eq!(format_row_estimate(0), "~0 rows");
        assert_eq!(format_row_estimate(42), "~42 rows");
        assert_eq!(format_row_estimate(999), "~999 rows");
    }

    #[test]
    fn format_row_estimate_thousands_use_k_abbreviation() {
        assert_eq!(format_row_estimate(1_000), "~1.0k rows");
        assert_eq!(format_row_estimate(1_234), "~1.2k rows");
        assert_eq!(format_row_estimate(999_999), "~1000.0k rows");
    }

    #[test]
    fn format_row_estimate_millions_use_m_abbreviation() {
        assert_eq!(format_row_estimate(1_000_000), "~1.0M rows");
        assert_eq!(format_row_estimate(1_234_000), "~1.2M rows");
    }

    #[test]
    fn format_row_estimate_clamps_negative_to_zero() {
        assert_eq!(format_row_estimate(-5), "~0 rows");
    }
}
