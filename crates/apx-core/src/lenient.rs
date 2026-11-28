//! Forgiving YAML field readers.
//!
//! The original apx parsed definitions with yaml.v2, which turns `null` into
//! the zero value, accepts numbers where strings are expected (`base: 22.04`)
//! and reads `yes`/`no` as booleans. Hand-written definition files in the wild
//! rely on that, so the same leniency is kept here.

use serde::de::Error as _;
use serde::{Deserialize, Deserializer};
use serde_yaml_ng::Value;

fn scalar_to_string<E: serde::de::Error>(value: Value) -> Result<String, E> {
    match value {
        Value::Null => Ok(String::new()),
        Value::String(text) => Ok(text),
        Value::Bool(flag) => Ok(flag.to_string()),
        Value::Number(number) => Ok(number.to_string()),
        other => Err(E::custom(format!("expected a plain value, found {other:?}"))),
    }
}

pub fn string<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    scalar_to_string(Value::deserialize(deserializer)?)
}

pub fn strings<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Null => Ok(Vec::new()),
        Value::Sequence(items) => items.into_iter().map(scalar_to_string).collect(),
        other => Err(D::Error::custom(format!("expected a list, found {other:?}"))),
    }
}

pub fn boolean<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Null => Ok(false),
        Value::Bool(flag) => Ok(flag),
        Value::String(text) => match text.to_ascii_lowercase().as_str() {
            "y" | "yes" | "on" | "true" => Ok(true),
            "n" | "no" | "off" | "false" => Ok(false),
            _ => Err(D::Error::custom(format!("expected a boolean, found '{text}'"))),
        },
        other => Err(D::Error::custom(format!("expected a boolean, found {other:?}"))),
    }
}

pub fn small_int<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Null => Ok(0),
        Value::Number(number) => number
            .as_u64()
            .and_then(|value| u8::try_from(value).ok())
            .ok_or_else(|| D::Error::custom("expected a small positive number")),
        other => Err(D::Error::custom(format!("expected a number, found {other:?}"))),
    }
}
