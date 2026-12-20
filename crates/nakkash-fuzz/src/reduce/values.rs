//! The simpler values a reduction tries in place of one it cannot take
//! out, each a step down a ladder: a number toward 0, 1 or a round number,
//! a flag to off, a colour to black or white, a text to its first
//! character, a point toward the origin.
//!
//! Each ladder only goes down: every value it offers is written in fewer
//! characters, or is nearer zero in as few, so a reduction that keeps
//! taking the first step it has not tried ends.

use nakkash_format::{is_color, key};
use serde_json::{Number, Value};

/// The colours a colour steps down to, darkest first.
const COLOURS: [&str; 2] = ["#000000", "#FFFFFF"];

/// The simpler values `value` steps down to, simplest first; `key` is the
/// key it is written under, which says when a string is words.
pub fn ladder(key: &str, value: &Value) -> Vec<Value> {
    let steps = match value {
        Value::Bool(true) => vec![Value::Bool(false)],
        Value::Number(n) => n.as_f64().map(numbers).unwrap_or_default(),
        Value::String(text) if is_color(value) => colours(text),
        Value::String(text) if key == key::TEXT => first_char(text),
        Value::Array(items) if !items.is_empty() && items.iter().all(Value::is_number) => {
            points(items)
        }
        _ => Vec::new(),
    };
    steps.into_iter().filter(|step| step != value).collect()
}

/// The numbers `n` steps down to: 0, 1, its rounding and its rounding to a
/// tenth, those simpler than it.
fn numbers(n: f64) -> Vec<Value> {
    let tenth = (n * 10.0).round() / 10.0;
    [0.0, 1.0, n.round(), tenth]
        .into_iter()
        .filter(|&c| simpler(c, n))
        .fold(Vec::new(), |mut out, c| {
            if !out.contains(&c) {
                out.push(c);
            }
            out
        })
        .into_iter()
        .filter_map(number)
        .collect()
}

/// Whether `c` is simpler than `n`: written in fewer characters, or in as
/// few and nearer zero.
fn simpler(c: f64, n: f64) -> bool {
    let (wc, wn) = (written(c).len(), written(n).len());
    c != n && (wc < wn || (wc == wn && c.abs() < n.abs()))
}

/// `n` as JSON writes it: an integer without a fraction.
fn written(n: f64) -> String {
    number(n).map(|v| v.to_string()).unwrap_or_default()
}

/// `n` as a JSON number, whole when it is.
fn number(n: f64) -> Option<Value> {
    let whole = n.fract() == 0.0 && n.abs() < 1e15;
    // Whole values below 1e15 are exact as integers.
    #[expect(clippy::cast_possible_truncation, reason = "whole and below 1e15")]
    let int = whole.then(|| Value::from(n as i64));
    int.or_else(|| Number::from_f64(n).map(Value::Number))
}

/// The colours a colour steps down to.
fn colours(text: &str) -> Vec<Value> {
    COLOURS
        .iter()
        .filter(|c| !c.eq_ignore_ascii_case(text))
        .map(|c| Value::from(*c))
        .collect()
}

/// A text's first character, when it has more.
fn first_char(text: &str) -> Vec<Value> {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(first), Some(_)) => vec![Value::from(first.to_string())],
        _ => Vec::new(),
    }
}

/// A point's steps: every component 0, then each rounded.
fn points(items: &[Value]) -> Vec<Value> {
    let zero = Value::Array(items.iter().map(|_| Value::from(0)).collect());
    let rounded: Option<Vec<Value>> = items
        .iter()
        .map(|v| v.as_f64().and_then(|n| number(n.round())))
        .collect();
    [Some(zero), rounded.map(Value::Array)]
        .into_iter()
        .flatten()
        .collect()
}

#[cfg(test)]
#[path = "../../tests/unit/reduce/values.rs"]
mod tests;
