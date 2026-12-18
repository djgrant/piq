//! Scan and filter constraints.

use crate::value::{js_number_to_string, Value};
use serde_json::Value as Json;

#[derive(Debug, Clone)]
pub enum Constraint {
    Equals(Value),
    EqualsFolded(String),
    Contains { needle: String, ignore_case: bool },
    /// A constraint on a list, which compares by identity in JavaScript and so
    /// never matches
    Never,
}

fn scalar(json: &Json) -> Option<Value> {
    Some(match json {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => Value::Number(n.as_f64()?),
        Json::String(s) => Value::String(s.clone()),
        Json::Array(_) | Json::Object(_) => return None,
    })
}

impl Constraint {
    pub fn parse(json: &Json) -> Result<Self, String> {
        let Json::Object(op) = json else {
            return Ok(scalar(json).map_or(Self::Never, Self::Equals));
        };
        let invalid = || {
            format!(
                "Invalid constraint {json}. Use {{ equals: value }} or {{ contains: 'text' }}, \
                 optionally with ignoreCase: true."
            )
        };
        if op.keys().any(|k| !matches!(k.as_str(), "equals" | "contains" | "ignoreCase")) {
            return Err(invalid());
        }
        let ignore_case = match op.get("ignoreCase") {
            None => false,
            Some(Json::Bool(b)) => *b,
            Some(_) => return Err(invalid()),
        };
        match (op.get("equals"), op.get("contains")) {
            (Some(value), None) => Ok(match scalar(value) {
                Some(Value::String(s)) if ignore_case => Self::EqualsFolded(s.to_lowercase()),
                Some(value) => Self::Equals(value),
                None => Self::Never,
            }),
            (None, Some(Json::String(s))) => Ok(Self::Contains {
                needle: if ignore_case { s.to_lowercase() } else { s.clone() },
                ignore_case,
            }),
            _ => Err(invalid()),
        }
    }

    /// Parses a constraint on a path param. Params are always strings, so
    /// exact values are converted to strings first.
    pub fn parse_scan(json: &Json) -> Result<Self, String> {
        Ok(match Self::parse(json)? {
            Self::Equals(Value::Number(n)) => Self::Equals(Value::String(js_number_to_string(n))),
            Self::Equals(Value::Bool(b)) => Self::Equals(Value::String(b.to_string())),
            Self::Equals(Value::Null) => Self::Equals(Value::String("null".into())),
            other => other,
        })
    }

    pub fn matches_str(&self, actual: &str) -> bool {
        match self {
            Self::Equals(Value::String(s)) => s == actual,
            Self::Equals(_) | Self::Never => false,
            Self::EqualsFolded(s) => actual.to_lowercase() == *s,
            Self::Contains { needle, ignore_case: false } => actual.contains(needle.as_str()),
            Self::Contains { needle, ignore_case: true } => {
                actual.to_lowercase().contains(needle.as_str())
            }
        }
    }

    pub fn matches(&self, actual: Option<&Value>) -> bool {
        match (self, actual) {
            (_, None) => false,
            (_, Some(Value::String(s))) => self.matches_str(s),
            (Self::Contains { .. }, Some(Value::Array(items))) => items
                .iter()
                .any(|v| matches!(v, Value::String(s) if self.matches_str(s))),
            (Self::Equals(Value::Array(_)), _) => false,
            (Self::Equals(expected), Some(actual)) => expected == actual,
            _ => false,
        }
    }
}
