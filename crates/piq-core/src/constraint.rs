use crate::unicode::{compose, contains_word};
use crate::value::{compare_str, js_number, js_trim, Value};
use serde::ser::SerializeMap;
use serde::{de, Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value as Json;
use std::borrow::Cow;
use std::cmp::Ordering;

/// A test for one param or field.
///
/// In JSON, a plain value matches exactly. An object has exactly one test,
/// such as `{ "contains": "text" }` or `{ "gte": 1, "lt": 5 }`. `spec/README.md`
/// defines them all. [`Plan::new`](crate::Plan::new) rejects invalid values.
#[derive(Debug, Clone, PartialEq)]
pub enum Constraint {
    Equals {
        value: Value,
        ignore_case: bool,
    },
    Contains {
        text: String,
        ignore_case: bool,
    },
    /// Matches a whole word or phrase
    Word {
        text: String,
        ignore_case: bool,
    },
    /// Matches when `Equals` matches any of the values
    In {
        values: Vec<Value>,
        ignore_case: bool,
    },
    /// Matches exactly what the other constraint does not, which includes
    /// documents that lack the field
    Not(Box<Constraint>),
    /// Tests whether there is a value other than null and the empty list
    Exists(bool),
    Range(Range),
}

/// Matches values between two bounds, or on one side of a single bound.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Range {
    pub lower: Option<Bound>,
    pub upper: Option<Bound>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bound {
    /// A number, or text. Both bounds of a range must have the same type
    pub value: Value,
    /// Whether a value equal to the bound matches
    pub inclusive: bool,
}

impl Constraint {
    pub fn equals(value: Value) -> Self {
        Self::Equals {
            value,
            ignore_case: false,
        }
    }

    /// Returns whether this is `equals: null`, which places no constraint on a
    /// param.
    pub(crate) fn is_null(&self) -> bool {
        matches!(
            self,
            Self::Equals {
                value: Value::Null,
                ..
            }
        )
    }

    /// Checks the rules that the types do not enforce. The error says what is
    /// wrong with the constraint.
    pub(crate) fn check(&self) -> Result<(), &'static str> {
        let is_list_or_object = |v: &Value| matches!(v, Value::Array(_) | Value::Object(_));
        match self {
            Self::Equals { value, .. } if is_list_or_object(value) => {
                Err("A value to match cannot be a list or an object")
            }
            Self::In { values, .. } if values.iter().any(is_list_or_object) => {
                Err("The values of `in` cannot be lists or objects")
            }
            Self::Word { text, .. } if js_trim(text).is_empty() => Err("`word` needs some text"),
            Self::Not(inner) => inner.check(),
            Self::Range(range) => range.check(),
            _ => Ok(()),
        }
    }

    /// Prepares the constraint for [`Self::matches`].
    pub(crate) fn for_field(&self) -> Self {
        let mut constraint = self.clone();
        constraint.prepare(false);
        constraint
    }

    /// Prepares the constraint for [`Self::matches_param`]. Params are always
    /// composed strings. Returns `None` for null, which places no constraint on
    /// a param.
    pub(crate) fn for_param(&self) -> Option<Self> {
        if self.is_null() {
            return None;
        }
        let mut constraint = self.clone();
        constraint.prepare(true);
        Some(constraint)
    }

    /// Puts text in lower case if the constraint ignores case. For a param,
    /// also composes text, and converts the numbers and booleans of `Equals` and
    /// `In` to text.
    fn prepare(&mut self, is_param: bool) {
        let prepare_text = |text: &mut String, ignore_case: bool| {
            if is_param {
                *text = compose(text).into_owned();
            }
            if ignore_case {
                *text = text.to_lowercase();
            }
        };
        let prepare_value = |value: &mut Value, ignore_case: bool| {
            if is_param && matches!(value, Value::Bool(_) | Value::Number(_)) {
                *value = Value::String(value.to_js_string());
            }
            if let Value::String(text) = value {
                prepare_text(text, ignore_case);
            }
        };
        match self {
            Self::Equals { value, ignore_case } => prepare_value(value, *ignore_case),
            Self::In {
                values,
                ignore_case,
            } => {
                for value in values {
                    prepare_value(value, *ignore_case);
                }
            }
            Self::Contains { text, ignore_case } | Self::Word { text, ignore_case } => {
                prepare_text(text, *ignore_case)
            }
            Self::Not(inner) => inner.prepare(is_param),
            Self::Exists(_) => {}
            Self::Range(Range { lower, upper }) => {
                // Numbers are not converted to text, as `matches_param` reads
                // the param as a number to compare it with them
                for bound in [lower, upper].into_iter().flatten() {
                    if let Value::String(text) = &mut bound.value {
                        prepare_text(text, false);
                    }
                }
            }
        }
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

    /// Tests a param, which is `None` when the path does not have it. The
    /// constraint must come from [`Self::for_param`].
    pub(crate) fn matches_param(&self, actual: Option<&str>) -> bool {
        match (self, actual) {
            (Self::Not(inner), _) => !inner.matches_param(actual),
            (Self::Exists(expected), _) => *expected == actual.is_some(),
            (_, None) => false,
            (Self::Range(range), Some(text)) => range.contains(|bound| match bound {
                Value::Number(bound) => js_number(text)
                    .filter(|n| n.is_finite())?
                    .partial_cmp(bound),
                _ => compare_text(text, bound),
            }),
            (_, Some(text)) => self.matches_str(text),
        }
    }

    /// Tests a field, which is `None` when the document lacks it. The
    /// constraint must come from [`Self::for_field`].
    pub(crate) fn matches(&self, actual: Option<&Value>) -> bool {
        match (self, actual) {
            (Self::Not(inner), _) => !inner.matches(actual),
            (Self::Exists(expected), _) => {
                let exists = match actual {
                    None | Some(Value::Null) => false,
                    Some(Value::Array(items)) => !items.is_empty(),
                    Some(_) => true,
                };
                *expected == exists
            }
            (_, None) => false,
            (_, Some(Value::Array(items))) => items.iter().any(|item| self.matches_item(item)),
            (_, Some(value)) => self.matches_item(value),
        }
    }

    /// Tests a value that is not a list, or an item of a list.
    fn matches_item(&self, actual: &Value) -> bool {
        match (self, actual) {
            (_, Value::Array(_) | Value::Object(_)) => false,
            (_, Value::String(s)) => self.matches_str(s),
            (Self::Equals { value, .. }, actual) => value == actual,
            (Self::In { values, .. }, actual) => values.contains(actual),
            (Self::Range(range), Value::Number(n)) => range.contains(|bound| match bound {
                Value::Number(bound) => n.partial_cmp(bound),
                _ => None,
            }),
            _ => false,
        }
    }

    fn matches_str(&self, actual: &str) -> bool {
        let fold = |ignore_case: &bool| match ignore_case {
            true => Cow::Owned(actual.to_lowercase()),
            false => Cow::Borrowed(actual),
        };
        let equals = |value: &Value, actual: &str| matches!(value, Value::String(s) if s == actual);
        match self {
            Self::Equals { value, ignore_case } => equals(value, &fold(ignore_case)),
            Self::Contains { text, ignore_case } => fold(ignore_case).contains(text.as_str()),
            Self::Word { text, ignore_case } => contains_word(&fold(ignore_case), text),
            Self::In {
                values,
                ignore_case,
            } => {
                let actual = fold(ignore_case);
                values.iter().any(|value| equals(value, &actual))
            }
            Self::Range(range) => range.contains(|bound| compare_text(actual, bound)),
            Self::Not(_) | Self::Exists(_) => unreachable!("these do not test single values"),
        }
    }
}

fn compare_text(actual: &str, bound: &Value) -> Option<Ordering> {
    match bound {
        Value::String(bound) => Some(compare_str(actual, bound)),
        _ => None,
    }
}

impl Range {
    fn check(&self) -> Result<(), &'static str> {
        let is_number = |bound: &Bound| match &bound.value {
            Value::Number(n) if !n.is_nan() => Ok(true),
            Value::String(_) => Ok(false),
            _ => Err("The bounds of a range must be numbers or text"),
        };
        let lower = self.lower.as_ref().map(is_number).transpose()?;
        let upper = self.upper.as_ref().map(is_number).transpose()?;
        match (lower, upper) {
            (None, None) => Err("A range needs a bound"),
            (Some(lower), Some(upper)) if lower != upper => {
                Err("A range cannot have both a number and text as its bounds")
            }
            _ => Ok(()),
        }
    }

    /// Tests a value, given a function that compares it with a bound. The
    /// function returns `None` when the types differ.
    fn contains(&self, compare: impl Fn(&Value) -> Option<Ordering>) -> bool {
        let within = |bound: &Option<Bound>, side: Ordering| {
            bound.as_ref().is_none_or(|bound| {
                compare(&bound.value)
                    .is_some_and(|order| order == side || (bound.inclusive && order.is_eq()))
            })
        };
        within(&self.lower, Ordering::Greater) && within(&self.upper, Ordering::Less)
    }
}

impl Serialize for Constraint {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut object = serializer.serialize_map(None)?;
        let ignore_case = match self {
            Self::Equals { value, ignore_case } => {
                object.serialize_entry("equals", value)?;
                *ignore_case
            }
            Self::Contains { text, ignore_case } => {
                object.serialize_entry("contains", text)?;
                *ignore_case
            }
            Self::Word { text, ignore_case } => {
                object.serialize_entry("word", text)?;
                *ignore_case
            }
            Self::In {
                values,
                ignore_case,
            } => {
                object.serialize_entry("in", values)?;
                *ignore_case
            }
            Self::Not(inner) => {
                object.serialize_entry("not", inner)?;
                false
            }
            Self::Exists(expected) => {
                object.serialize_entry("exists", expected)?;
                false
            }
            Self::Range(range) => {
                let names = [(&range.lower, ["gt", "gte"]), (&range.upper, ["lt", "lte"])];
                for (bound, [exclusive, inclusive]) in names {
                    if let Some(bound) = bound {
                        let name = if bound.inclusive {
                            inclusive
                        } else {
                            exclusive
                        };
                        object.serialize_entry(name, &bound.value)?;
                    }
                }
                false
            }
        };
        if ignore_case {
            object.serialize_entry("ignoreCase", &true)?;
        }
        object.end()
    }
}

impl<'de> Deserialize<'de> for Constraint {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        parse_json(&Json::deserialize(deserializer)?).map_err(de::Error::custom)
    }
}

/// Reads the JSON form of a constraint. The error is a message for the user.
pub(crate) fn parse_json(json: &Json) -> Result<Constraint, String> {
    parse(json).map_err(|problem| format!("Invalid constraint {json}. {problem}."))
}

fn parse(json: &Json) -> Result<Constraint, String> {
    let Json::Object(object) = json else {
        return Ok(Constraint::equals(Value::from(json.clone())));
    };
    let mut ignore_case = None;
    let mut range = Range::default();
    let mut test = None;
    for (key, value) in object {
        let text = || match value {
            Json::String(text) => Ok(text.clone()),
            _ => Err(format!("`{key}` must be text")),
        };
        let flag = || {
            let error = || format!("`{key}` must be true or false");
            value.as_bool().ok_or_else(error)
        };
        let found = match key.as_str() {
            "ignoreCase" => {
                ignore_case = Some(flag()?);
                continue;
            }
            "gt" | "gte" | "lt" | "lte" => {
                let side = match key.starts_with('g') {
                    true => &mut range.lower,
                    false => &mut range.upper,
                };
                let bound = Bound {
                    value: Value::from(value.clone()),
                    inclusive: key.ends_with('e'),
                };
                if side.replace(bound).is_some() {
                    return Err("A range can have one lower and one upper bound".into());
                }
                continue;
            }
            "equals" => Constraint::equals(Value::from(value.clone())),
            "contains" => Constraint::Contains {
                text: text()?,
                ignore_case: false,
            },
            "word" => Constraint::Word {
                text: text()?,
                ignore_case: false,
            },
            "in" => Constraint::In {
                values: match value {
                    Json::Array(values) => values.iter().cloned().map(Value::from).collect(),
                    _ => return Err("`in` must be a list".into()),
                },
                ignore_case: false,
            },
            "not" => Constraint::Not(Box::new(parse(value)?)),
            "exists" => Constraint::Exists(flag()?),
            _ => return Err(format!("`{key}` is not a test")),
        };
        if test.replace(found).is_some() {
            return Err("Use only one test".into());
        }
    }
    let has_range = range != Range::default();
    let mut constraint =
        match test {
            Some(_) if has_range => return Err("Use only one test".into()),
            Some(test) => test,
            None if has_range => Constraint::Range(range),
            None => return Err(
                "Use one of equals, contains, word, in, not, exists, or a range with gt, gte, lt \
                 or lte"
                    .into(),
            ),
        };
    if let Some(value) = ignore_case {
        match &mut constraint {
            Constraint::Equals { ignore_case, .. }
            | Constraint::Contains { ignore_case, .. }
            | Constraint::Word { ignore_case, .. }
            | Constraint::In { ignore_case, .. } => *ignore_case = value,
            _ => return Err("`ignoreCase` only works with equals, contains, word and in".into()),
        }
    }
    Ok(constraint)
}

#[cfg(test)]
mod tests {
    use super::Constraint;
    use crate::Value;

    #[test]
    fn case_insensitive_filters_use_the_lowercase_mapping_of_every_character() {
        let equals = |text| Constraint::Equals {
            value: Value::String(text),
            ignore_case: true,
        };
        for c in char::MIN..=char::MAX {
            let lower = equals(c.to_lowercase().collect());
            let text = c.to_string();
            assert_eq!(equals(text.clone()).for_field(), lower, "{c:?}");
            assert!(lower.matches_str(&text), "{c:?}");
        }
    }

    #[test]
    fn json_keeps_every_constraint() {
        for json in [
            r#"{"equals":null}"#,
            r#"{"equals":"a","ignoreCase":true}"#,
            r#"{"contains":"a"}"#,
            r#"{"word":"a","ignoreCase":true}"#,
            r#"{"in":["a",true,null]}"#,
            r#"{"in":[],"ignoreCase":true}"#,
            r#"{"not":{"not":{"equals":"a"}}}"#,
            r#"{"exists":false}"#,
            r#"{"gt":"a","lte":"b"}"#,
            r#"{"gte":1.5}"#,
            r#"{"lt":1.5}"#,
        ] {
            let constraint: Constraint = serde_json::from_str(json).unwrap();
            assert_eq!(serde_json::to_string(&constraint).unwrap(), json);
        }
    }

    #[test]
    fn errors_name_the_problem() {
        let error = |json| {
            serde_json::from_str::<Constraint>(json)
                .unwrap_err()
                .to_string()
        };
        assert!(error(r#"{"contain":"a"}"#).contains("`contain` is not a test"));
        assert!(error(r#"{"gt":1,"gte":1}"#).contains("one lower and one upper bound"));
        assert!(error(r#"{"not":{"word":1}}"#).contains("`word` must be text"));
        assert!(error(r#"{"exists":true,"ignoreCase":true}"#).contains("only works with equals"));
    }
}
