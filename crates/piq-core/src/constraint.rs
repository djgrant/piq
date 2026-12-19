use crate::unicode::compose;
use crate::value::{js_number_to_string, Value};
use serde::ser::SerializeMap;
use serde::{de, Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value as Json;

/// A test for one param or field.
///
/// In JSON, a plain value matches exactly. An object is an operator:
/// `{ "equals": value }` or `{ "contains": "text" }`, either with
/// `"ignoreCase": true`.
#[derive(Debug, Clone, PartialEq)]
pub enum Constraint {
    Equals { value: Value, ignore_case: bool },
    Contains { text: String, ignore_case: bool },
}

impl Constraint {
    pub fn equals(value: Value) -> Self {
        Self::Equals {
            value,
            ignore_case: false,
        }
    }

    /// Adapts a constraint to path params, which are always composed strings.
    /// Returns `None` for null, which places no constraint on a param.
    pub(crate) fn for_param(&self) -> Option<Self> {
        let (value, ignore_case) = match self {
            Self::Contains { text, ignore_case } => {
                return Some(Self::Contains {
                    text: compose(text).into_owned(),
                    ignore_case: *ignore_case,
                })
            }
            Self::Equals { value, ignore_case } => (value, *ignore_case),
        };
        let value = match value {
            Value::Null => return None,
            Value::Bool(b) => Value::String(b.to_string()),
            Value::Number(n) => Value::String(js_number_to_string(*n)),
            Value::String(text) => Value::String(compose(text).into_owned()),
            other => other.clone(),
        };
        Some(Self::Equals { value, ignore_case })
    }

    /// Returns the only string that can match, if there is just one.
    pub(crate) fn exact_str(&self) -> Option<&str> {
        match self {
            Self::Equals {
                value: Value::String(s),
                ignore_case: false,
            } => Some(s),
            _ => None,
        }
    }

    pub(crate) fn matches_str(&self, actual: &str) -> bool {
        match self {
            Self::Equals {
                value: Value::String(s),
                ignore_case: false,
            } => actual == s,
            Self::Equals {
                value: Value::String(s),
                ignore_case: true,
            } => actual.to_lowercase() == s.to_lowercase(),
            Self::Equals { .. } => false,
            Self::Contains {
                text,
                ignore_case: false,
            } => actual.contains(text.as_str()),
            Self::Contains {
                text,
                ignore_case: true,
            } => actual.to_lowercase().contains(&text.to_lowercase()),
        }
    }

    pub(crate) fn matches(&self, actual: &Value) -> bool {
        match (self, actual) {
            (_, Value::String(s)) => self.matches_str(s),
            (Self::Contains { .. }, Value::Array(items)) => items
                .iter()
                .any(|item| matches!(item, Value::String(s) if self.matches_str(s))),
            // Lists compare by identity in JavaScript, so they are never equal
            (Self::Equals { .. }, Value::Array(_) | Value::Object(_)) => false,
            (Self::Equals { value, .. }, actual) => value == actual,
            _ => false,
        }
    }
}

impl Serialize for Constraint {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut operator = serializer.serialize_map(None)?;
        let ignore_case = match self {
            Self::Equals { value, ignore_case } => {
                operator.serialize_entry("equals", value)?;
                ignore_case
            }
            Self::Contains { text, ignore_case } => {
                operator.serialize_entry("contains", text)?;
                ignore_case
            }
        };
        if *ignore_case {
            operator.serialize_entry("ignoreCase", ignore_case)?;
        }
        operator.end()
    }
}

impl<'de> Deserialize<'de> for Constraint {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let json = Json::deserialize(deserializer)?;
        let Json::Object(operator) = &json else {
            return Ok(Self::equals(Value::from(json)));
        };
        let invalid = || {
            de::Error::custom(format!(
                "Invalid constraint {json}. Use {{ equals: value }} or {{ contains: 'text' }}, \
                 optionally with ignoreCase: true."
            ))
        };
        let mut ignore_case = false;
        let mut test = None;
        for (key, value) in operator {
            match (key.as_str(), value) {
                ("ignoreCase", Json::Bool(b)) => ignore_case = *b,
                ("equals" | "contains", _) if test.is_none() => test = Some((key, value)),
                _ => return Err(invalid()),
            }
        }
        match test {
            Some((key, value)) if key == "equals" => Ok(Self::Equals {
                value: Value::from(value.clone()),
                ignore_case,
            }),
            Some((_, Json::String(text))) => Ok(Self::Contains {
                text: text.clone(),
                ignore_case,
            }),
            _ => Err(invalid()),
        }
    }
}
