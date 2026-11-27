//! How a module shows one value from a query.

use super::spec::Format;

/// `display` (the cell as the database returned it) formatted for a
/// metric or a bar label. `number` is the cell's numeric value, when it has
/// one. With no format, numbers get thousands separators and anything else
/// is shown as is.
pub fn format_value(
    display: &str,
    number: Option<f64>,
    format: Option<Format>,
    prefix: Option<&str>,
    suffix: Option<&str>,
) -> String {
    let body = match (format, number) {
        (Some(Format::Plain), _) | (_, None) => display.to_string(),
        (Some(Format::Percent), Some(value)) => format!("{}%", grouped(value * 100.0, 1)),
        (Some(Format::Number) | None, Some(value)) => grouped(value, 2),
    };
    format!(
        "{}{body}{}",
        prefix.unwrap_or_default(),
        suffix.unwrap_or_default()
    )
}

/// `value` with at most `decimals` decimals (trailing zeros dropped) and a
/// comma between thousands.
fn grouped(value: f64, decimals: usize) -> String {
    let fixed = format!("{:.*}", decimals, value.abs());
    let (whole, fraction) = fixed.split_once('.').unwrap_or((&fixed, ""));
    let fraction = fraction.trim_end_matches('0');

    let mut digits = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            digits.push(',');
        }
        digits.push(digit);
    }
    let sign = if value < 0.0 && (digits != "0" || !fraction.is_empty()) {
        "-"
    } else {
        ""
    };
    if fraction.is_empty() {
        format!("{sign}{digits}")
    } else {
        format!("{sign}{digits}.{fraction}")
    }
}
