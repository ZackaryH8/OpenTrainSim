//! Building the values the movies take, and reading the ones they pass.

use std::collections::BTreeMap;

use ruffle_core::external::Value;

pub fn number(n: usize) -> Value {
    Value::Number(n as f64)
}

pub fn index(value: Option<&Value>) -> Option<usize> {
    match value {
        Some(Value::String(text)) => text.parse().ok(),
        _ => None,
    }
}

/// A string argument, or nothing.
pub fn text(value: Option<&Value>) -> &str {
    match value {
        Some(Value::String(text)) => text,
        _ => "",
    }
}

/// A number argument, or `or`.
pub fn integer(value: Option<&Value>, or: i64) -> i64 {
    match value {
        Some(Value::Number(n)) => *n as i64,
        _ => or,
    }
}

pub fn list(values: impl IntoIterator<Item = Value>) -> Value {
    Value::List(values.into_iter().collect())
}

pub fn object<const N: usize>(fields: [(&str, Value); N]) -> Value {
    Value::Object(BTreeMap::from(
        fields.map(|(name, value)| (name.to_owned(), value)),
    ))
}
