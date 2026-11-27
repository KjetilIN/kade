//! Binding the user's control values into a module's queries. A
//! `{{name}}` placeholder becomes SQL the app wrote itself — a number
//! clamped to its range, or one of the declared options quoted as a
//! string or, for a `column` param, as an identifier —
//! so nothing the user does with a control is spliced into SQL as typed.

use std::collections::BTreeMap;

use super::spec::{Param, UiSpec};
use crate::sql::ident::quote_identifier;

/// A control's current value.
#[derive(Debug, Clone, PartialEq)]
pub enum ParamValue {
    Number(f64),
    Choice(String),
}

pub type ParamValues = BTreeMap<String, ParamValue>;

/// Every param at its default.
pub fn defaults(spec: &UiSpec) -> ParamValues {
    spec.params
        .iter()
        .map(|(name, param)| {
            let value = match param {
                Param::Number { default, .. } => ParamValue::Number(*default),
                Param::Choice { default, .. } | Param::Column { default, .. } => {
                    ParamValue::Choice(default.clone())
                }
            };
            (name.clone(), value)
        })
        .collect()
}

/// The names of the `{{name}}` placeholders in `sql`, in order.
pub fn placeholders(sql: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut rest = sql;
    while let Some(open) = rest.find("{{") {
        let after = &rest[open + 2..];
        let Some(close) = after.find("}}") else {
            break;
        };
        names.push(after[..close].trim());
        rest = &after[close + 2..];
    }
    names
}

/// `sql` with each placeholder replaced by its param's value from `values`
/// (or its default). Fails on a placeholder no param declares.
pub fn bind(spec: &UiSpec, sql: &str, values: &ParamValues) -> Result<String, String> {
    let mut bound = String::with_capacity(sql.len());
    let mut rest = sql;
    while let Some(open) = rest.find("{{") {
        let after = &rest[open + 2..];
        let Some(close) = after.find("}}") else {
            break;
        };
        let name = after[..close].trim();
        let param = spec
            .param(name)
            .ok_or_else(|| format!("`{{{{{name}}}}}` isn't one of the module's params."))?;
        bound.push_str(&rest[..open]);
        bound.push_str(&literal(param, values.get(name)));
        rest = &after[close + 2..];
    }
    bound.push_str(rest);
    Ok(bound)
}

/// The slider's step: the param's own, or a hundredth of its range.
pub fn slider_step(param: &Param) -> f64 {
    match param {
        Param::Number { min, max, step, .. } => step
            .filter(|step| *step > 0.0)
            .unwrap_or((max - min) / 100.0),
        Param::Choice { .. } | Param::Column { .. } => 1.0,
    }
}

/// The SQL literal for `param` set to `value`. A value of the wrong kind,
/// or a choice that isn't among the options, falls back to the default.
fn literal(param: &Param, value: Option<&ParamValue>) -> String {
    match param {
        Param::Number {
            default,
            min,
            max,
            step,
            ..
        } => {
            let value = match value {
                Some(ParamValue::Number(value)) if value.is_finite() => *value,
                _ => *default,
            };
            number_literal(snap(value, *min, *max, *step))
        }
        Param::Choice {
            default, options, ..
        } => {
            let value = match value {
                Some(ParamValue::Choice(value)) if options.contains(value) => value,
                _ => default,
            };
            format!("'{}'", value.replace('\'', "''"))
        }
        Param::Column {
            default, options, ..
        } => {
            let value = match value {
                Some(ParamValue::Choice(value)) if options.contains(value) => value,
                _ => default,
            };
            quote_identifier(value)
        }
    }
}

/// `value` clamped to `min..=max` and rounded to the nearest step from
/// `min`, at the precision the step and `min` are written with — so
/// stepping by 0.1 gives 0.3, not 0.30000000000000004.
fn snap(value: f64, min: f64, max: f64, step: Option<f64>) -> f64 {
    let (low, high) = if min <= max { (min, max) } else { (max, min) };
    let value = value.clamp(low, high);
    match step {
        Some(step) if step > 0.0 => {
            let snapped = ((value - low) / step).round().mul_add(step, low).min(high);
            let precision = decimals(step).max(decimals(low));
            format!("{snapped:.precision$}").parse().unwrap_or(snapped)
        }
        _ => value,
    }
}

/// How many decimals `value` is written with, at most 15.
fn decimals(value: f64) -> usize {
    format!("{value}")
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len())
        .min(15)
}

/// A number as SQL. Negative numbers are parenthesised, so a placeholder
/// right after a minus sign can't turn into a `--` comment.
fn number_literal(value: f64) -> String {
    // Display writes the shortest exact form and never uses an exponent,
    // which SQL would read differently.
    let text = format!("{value}");
    if value < 0.0 {
        format!("({text})")
    } else {
        text
    }
}
