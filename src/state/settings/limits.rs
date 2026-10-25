//! The ranges and defaults of the numeric settings, and reading them from
//! what's typed into a field.

pub const MIN_FONT_SIZE: u8 = 10;
pub const MAX_FONT_SIZE: u8 = 24;
pub const DEFAULT_FONT_SIZE: u8 = 14;

pub const MIN_EDITOR_FONT_SIZE: u8 = 10;
pub const MAX_EDITOR_FONT_SIZE: u8 = 24;
pub const DEFAULT_EDITOR_FONT_SIZE: u8 = 14;
pub const DEFAULT_EDITOR_FONT_FAMILY: &str = "Space Mono";

pub const MIN_TAB_WIDTH: u8 = 1;
pub const MAX_TAB_WIDTH: u8 = 8;
pub const DEFAULT_TAB_WIDTH: u8 = 4;

pub const MIN_QUERY_TIMEOUT_SECS: u16 = 1;
pub const MAX_QUERY_TIMEOUT_SECS: u16 = 300;
pub const DEFAULT_QUERY_TIMEOUT_SECS: u16 = 30;

pub const MIN_DEFAULT_ROW_LIMIT: u32 = 10;
pub const MAX_DEFAULT_ROW_LIMIT: u32 = 10_000;
pub const DEFAULT_DEFAULT_ROW_LIMIT: u32 = 1_000;

/// `input` as a number clamped to `min..=max`, or `None` when it isn't a
/// whole number (the field then keeps its last valid value).
pub fn parse_clamped<T>(input: &str, min: T, max: T) -> Option<T>
where
    T: Into<i64> + TryFrom<i64> + Copy,
{
    let value = input.trim().parse::<i64>().ok()?;
    T::try_from(value.clamp(min.into(), max.into())).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_is_trimmed_parsed_and_clamped() {
        assert_eq!(
            parse_clamped(" 18 ", MIN_FONT_SIZE, MAX_FONT_SIZE),
            Some(18)
        );
        assert_eq!(
            parse_clamped("3", MIN_FONT_SIZE, MAX_FONT_SIZE),
            Some(MIN_FONT_SIZE)
        );
        assert_eq!(
            parse_clamped("500", MIN_FONT_SIZE, MAX_FONT_SIZE),
            Some(MAX_FONT_SIZE)
        );
        assert_eq!(
            parse_clamped("-5", MIN_DEFAULT_ROW_LIMIT, MAX_DEFAULT_ROW_LIMIT),
            Some(MIN_DEFAULT_ROW_LIMIT)
        );
    }

    #[test]
    fn non_numbers_are_rejected() {
        for bad in ["", "abc", "-", "1.5", "99999999999999999999"] {
            assert_eq!(
                parse_clamped(bad, MIN_TAB_WIDTH, MAX_TAB_WIDTH),
                None,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn defaults_are_inside_their_ranges() {
        assert!((MIN_FONT_SIZE..=MAX_FONT_SIZE).contains(&DEFAULT_FONT_SIZE));
        assert!((MIN_EDITOR_FONT_SIZE..=MAX_EDITOR_FONT_SIZE).contains(&DEFAULT_EDITOR_FONT_SIZE));
        assert!((MIN_TAB_WIDTH..=MAX_TAB_WIDTH).contains(&DEFAULT_TAB_WIDTH));
        assert!(
            (MIN_QUERY_TIMEOUT_SECS..=MAX_QUERY_TIMEOUT_SECS).contains(&DEFAULT_QUERY_TIMEOUT_SECS)
        );
        assert!(
            (MIN_DEFAULT_ROW_LIMIT..=MAX_DEFAULT_ROW_LIMIT).contains(&DEFAULT_DEFAULT_ROW_LIMIT)
        );
    }
}
