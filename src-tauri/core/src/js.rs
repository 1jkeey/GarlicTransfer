//! Reading the values the interface sends, with the rules of the JavaScript
//! it was written for (a missing value is `undefined`, "" is false...).
use serde_json::{Map, Value};

pub trait Js {
    /// `value?.name`
    fn key(&self, name: &str) -> &Value;
    fn text(&self) -> &str;
    fn string(&self) -> String;
    fn truthy(&self) -> bool;
    fn number(&self) -> f64;
}

static NULL: Value = Value::Null;

impl Js for Value {
    fn key(&self, name: &str) -> &Value {
        self.get(name).unwrap_or(&NULL)
    }

    /// The text of a string, "" for anything else.
    fn text(&self) -> &str {
        self.as_str().unwrap_or("")
    }

    /// `String(value)`, with "" for a missing value.
    fn string(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::String(text) => text.clone(),
            Value::Number(number) => number_text(number.as_f64().unwrap_or(f64::NAN)),
            Value::Bool(value) => value.to_string(),
            other => other.to_string(),
        }
    }

    fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(value) => *value,
            Value::Number(number) => number.as_f64().is_some_and(|value| value != 0.0 && !value.is_nan()),
            Value::String(text) => !text.is_empty(),
            _ => true,
        }
    }

    /// `Number(value)`, NaN for a missing value.
    fn number(&self) -> f64 {
        match self {
            Value::Number(number) => number.as_f64().unwrap_or(f64::NAN),
            Value::String(text) => parse_number(text),
            Value::Bool(value) => f64::from(*value),
            _ => f64::NAN,
        }
    }
}

pub fn parse_number(text: &str) -> f64 {
    let text = text.trim();
    if text.is_empty() {
        return 0.0;
    }
    if let Some(hex) = text.strip_prefix("0x") {
        return u64::from_str_radix(hex, 16).map_or(f64::NAN, |value| value as f64);
    }
    if text.bytes().any(|byte| !matches!(byte, b'0'..=b'9' | b'.' | b'-' | b'+' | b'e' | b'E')) {
        return f64::NAN;
    }
    text.parse().unwrap_or(f64::NAN)
}

pub fn number_text(value: f64) -> String {
    if value.is_nan() {
        "NaN".into()
    } else if value.fract() == 0.0 && value.abs() < 1e21 {
        format!("{value:.0}")
    } else {
        value.to_string()
    }
}

/// `Number(value) || fallback`
pub fn number_or(value: &Value, fallback: f64) -> f64 {
    let number = value.number();
    if number.is_nan() || number == 0.0 { fallback } else { number }
}

/// A whole number kept as such in the JSON sent to the interface.
pub fn num(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 9e15 { Value::from(value as i64) } else { Value::from(value) }
}

/// `{ ...base, ...extra }`
pub fn merge(base: &Value, extra: Value) -> Value {
    let mut result = base.as_object().cloned().unwrap_or_default();
    if let Value::Object(extra) = extra {
        result.extend(extra);
    }
    Value::Object(result)
}

pub fn object(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

pub fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// Close to `a.localeCompare(b)`: letters first by their lower case.
pub fn locale_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| b.cmp(a))
}

pub fn cut(text: &str, characters: usize) -> String {
    text.chars().take(characters).collect()
}
