use crate::{constraint, Constraint};
use indexmap::IndexMap;
use serde::{de, Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value as Json;

/// The constraints in a query's `scan` or `filter`, which groups can combine.
///
/// In JSON, a group is an object with a list under `any` or `all`, such as
/// `{ "any": [{ "from": "sam" }, { "to": "sam" }] }`. Every other object is
/// [`Conditions::Fields`]. [`Plan::new`](crate::Plan::new) returns an error when
/// a group is empty, or when an item of `any` has no constraint.
#[derive(Debug, Clone, PartialEq)]
pub enum Conditions {
    /// Constraints by the name of their param or field. All of them have to
    /// match
    Fields(IndexMap<String, Constraint>),
    /// At least one item has to match
    Any(Vec<Conditions>),
    /// Every item has to match
    All(Vec<Conditions>),
}

/// The part of a query that conditions belong to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Stage {
    Scan,
    Filter,
    Having,
}

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Self::Scan => "scan",
            Self::Filter => "filter",
            Self::Having => "having",
        }
    }
}

impl Default for Conditions {
    /// Returns conditions that everything matches.
    fn default() -> Self {
        Self::Fields(IndexMap::new())
    }
}

impl Conditions {
    /// Returns a constraint on a single param or field.
    pub fn field(name: impl Into<String>, constraint: Constraint) -> Self {
        Self::Fields(IndexMap::from([(name.into(), constraint)]))
    }

    /// Adds conditions that also have to match.
    pub fn add(&mut self, other: Self) {
        match (&mut *self, other) {
            (Self::Fields(fields), Self::Fields(others))
                if !others.keys().any(|name| fields.contains_key(name)) =>
            {
                fields.extend(others)
            }
            (Self::Fields(fields), other) if fields.is_empty() => *self = other,
            // An empty group is an error, which adding an item to it would hide
            (Self::All(items), other) if !items.is_empty() => items.push(other),
            (current, other) => *current = Self::All(vec![std::mem::take(current), other]),
        }
    }

    /// Checks the rules that the types do not enforce. The error is a message
    /// for the user.
    pub(crate) fn check(&self, stage: Stage) -> Result<(), String> {
        let (group, items) = match self {
            Self::Fields(fields) => {
                return fields.iter().try_for_each(|(name, constraint)| {
                    constraint.check().map_err(|problem| {
                        format!("Invalid {} for '{name}'. {problem}.", stage.name())
                    })
                })
            }
            Self::Any(items) => ("any", items),
            Self::All(items) => ("all", items),
        };
        let fail = |problem| Err(format!("Invalid {}. {problem}.", stage.name()));
        if items.is_empty() {
            return fail(format!("`{group}` needs at least one item"));
        }
        // An item without a constraint matches everything, so the whole group
        // would too
        if group == "any" && !items.iter().all(|item| item.has_constraint(stage)) {
            return fail("An item of `any` has no constraint".into());
        }
        items.iter().try_for_each(|item| item.check(stage))
    }

    fn has_constraint(&self, stage: Stage) -> bool {
        match self {
            Self::Fields(fields) => {
                let is_constraint = |c: &Constraint| stage != Stage::Scan || !c.is_null();
                fields.values().any(is_constraint)
            }
            // `check` makes sure that each item has a constraint
            Self::Any(_) => true,
            Self::All(items) => items.iter().any(|item| item.has_constraint(stage)),
        }
    }
}

impl Serialize for Conditions {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Fields(fields) => fields.serialize(serializer),
            Self::Any(items) => serializer.collect_map([("any", items)]),
            Self::All(items) => serializer.collect_map([("all", items)]),
        }
    }
}

impl<'de> Deserialize<'de> for Conditions {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        parse(&Json::deserialize(deserializer)?).map_err(de::Error::custom)
    }
}

fn parse(json: &Json) -> Result<Conditions, String> {
    let Json::Object(object) = json else {
        return Err(format!(
            "Expected an object of fields, or a group with `any` or `all`, got {json}"
        ));
    };
    for (key, group) in [
        ("any", Conditions::Any as fn(_) -> _),
        ("all", Conditions::All),
    ] {
        // A constraint is never a list, so a list is always a group. Any other
        // value is a constraint on a field with this name
        let Some(Json::Array(items)) = object.get(key) else {
            continue;
        };
        if object.len() > 1 {
            return Err(format!("A group with `{key}` cannot have other keys"));
        }
        return Ok(group(items.iter().map(parse).collect::<Result<_, _>>()?));
    }
    let fields = object
        .iter()
        .map(|(name, value)| Ok((name.clone(), constraint::parse_json(value)?)));
    Ok(Conditions::Fields(fields.collect::<Result<_, String>>()?))
}

#[cfg(test)]
mod tests {
    use super::{Conditions, Stage};

    fn parse(json: &str) -> Conditions {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn json_keeps_groups_and_fields() {
        for json in [
            r#"{}"#,
            r#"{"any":[{"a":{"gt":1.5}},{"all":[{"b":{"equals":"b"},"c":{"exists":true}}]}]}"#,
            // Fields with the names of groups
            r#"{"any":{"in":["a"]},"all":{"equals":null}}"#,
        ] {
            assert_eq!(serde_json::to_string(&parse(json)).unwrap(), json);
        }
    }

    #[test]
    fn errors_name_the_problem() {
        let error = |json| {
            let conditions = serde_json::from_str::<Conditions>(json);
            let checked = conditions.map(|c| c.check(Stage::Scan));
            checked.map_or_else(|e| e.to_string(), |result| result.unwrap_err())
        };
        for (json, expected) in [
            (r#"{"any":[{"a":1}],"b":1}"#, "`any` cannot have other keys"),
            (r#"{"all":["a"]}"#, "Expected an object of fields"),
            (
                r#"{"any":[{"a":{"contain":"b"}}]}"#,
                "`contain` is not a test",
            ),
            (r#"{"any":[]}"#, "`any` needs at least one item"),
            (
                r#"{"all":[{"any":[{}]}]}"#,
                "An item of `any` has no constraint",
            ),
            (
                r#"{"any":[{"a":1},{"all":[{"a":null}]}]}"#,
                "An item of `any` has no constraint",
            ),
            (
                r#"{"all":[{"a":{"word":" "}}]}"#,
                "Invalid scan for 'a'. `word` needs",
            ),
        ] {
            let error = error(json);
            assert!(error.contains(expected), "{json} gave {error}");
        }
    }

    #[test]
    fn adding_conditions_keeps_the_earlier_ones() {
        let any = r#"{"any":[{"a":1}]}"#;
        for (added, expected) in [
            (vec![r#"{"a":1}"#, r#"{"b":2}"#], r#"{"a":1,"b":2}"#),
            (
                vec![r#"{"a":1}"#, r#"{"a":null}"#, any],
                r#"{"all":[{"a":1},{"a":null},{"any":[{"a":1}]}]}"#,
            ),
            (vec!["{}", any], any),
        ] {
            let mut conditions = Conditions::default();
            for json in &added {
                conditions.add(parse(json));
            }
            assert_eq!(conditions, parse(expected), "{added:?}");
        }

        let mut empty = parse(r#"{"all":[]}"#);
        empty.add(parse(r#"{"a":1}"#));
        assert!(empty.check(Stage::Filter).is_err());
    }
}
