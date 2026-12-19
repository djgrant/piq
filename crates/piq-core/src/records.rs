//! Applies queries to records that something other than the engine fetched.

use crate::plan::{check_constraints, flatten, wildcard_sort, Condition};
use crate::rows::Column;
use crate::unicode::compose;
use crate::value::compare;
use crate::{Direction, Error, Query, Rows, Value};
use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::fmt;

const NAMESPACES: [&str; 4] = ["params", "frontmatter", "body", "file"];

/// The largest integer that every language can read from JSON exactly.
const MAX_INTEGER: u64 = (1 << 53) - 1;

/// A query that is ready to run on the records of a custom resolver.
///
/// A resolver fetches the records that might match, and the plan does the rest:
///
/// ```
/// # fn main() -> Result<(), piq_core::Error> {
/// use piq_core::{Constraint, Keys, Query, RecordPlan, Value};
///
/// let fields = ["params.id", "frontmatter.from"].map(String::from);
/// let query = Query::select(["params.id"])
///     .filter("from", Constraint::equals(Value::String("sam".into())));
/// let plan = RecordPlan::new(&fields, &query)?;
/// assert_eq!(plan.fields(), ["params.id", "frontmatter.from"]);
///
/// let rows = plan.run(
///     r#"[
///         { "params": { "id": "a" }, "frontmatter": { "from": "sam" } },
///         { "params": { "id": "b" }, "frontmatter": { "from": "alex" } }
///     ]"#,
/// )?;
/// assert_eq!(rows.to_json(Keys::Path), r#"[{"params.id":"a"}]"#);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
pub struct RecordPlan {
    /// The fields that the query uses. Every index below is into this list
    fields: Vec<String>,
    scan: Vec<Condition>,
    filter: Vec<Condition>,
    columns: Vec<Column>,
    /// The source of each column
    select: Vec<Source>,
    sort: Vec<(usize, Direction)>,
    offset: usize,
    limit: Option<usize>,
}

#[derive(Debug, Clone)]
enum Source {
    Field(usize),
    /// The fields that a wildcard stands for
    Namespace(Vec<usize>),
}

/// The values of one record, in the order of [`RecordPlan::fields`].
type Values = Vec<Option<Value>>;

impl RecordPlan {
    /// Prepares a query. `fields` lists the full path of every field that the
    /// resolver has, such as `frontmatter.from`. A query that uses any other
    /// field is an error.
    pub fn new(fields: &[String], query: &Query) -> Result<Self, Error> {
        for field in fields {
            check_field(field)?;
        }
        check_constraints(query)?;

        let mut used = vec![];
        let mut index = |path: &str| {
            if !fields.iter().any(|field| field == path) {
                return Err(unknown_field(path, fields));
            }
            let found = used.iter().position(|field| field == path);
            Ok(found.unwrap_or_else(|| {
                used.push(path.to_owned());
                used.len() - 1
            }))
        };

        let select = query.select.iter().map(|path| {
            let Some(namespace) = path.strip_suffix('*').filter(|n| n.ends_with('.')) else {
                return Ok(Source::Field(index(path)?));
            };
            let matching = fields.iter().filter(|field| field.starts_with(namespace));
            let indexes = matching.map(|field| index(field));
            let indexes = indexes.collect::<Result<Vec<_>, _>>()?;
            match indexes.is_empty() {
                true => Err(unknown_field(path, fields)),
                false => Ok(Source::Namespace(indexes)),
            }
        });
        let select = select.collect::<Result<_, _>>()?;
        let scan = flatten(&query.scan, &mut |name, constraint| {
            let index = index(&format!("params.{name}"))?;
            let constraint = constraint.for_param();
            Ok(constraint.map(|constraint| Condition::Test(index, constraint)))
        })?;
        let filter = flatten(&query.filter, &mut |name, constraint| {
            let index = index(&format!("frontmatter.{name}"))?;
            Ok(Some(Condition::Test(index, constraint.for_field())))
        })?;
        let sort = query.sort.iter().map(|key| match wildcard_sort(&key.path) {
            Some(error) => Err(error),
            None => Ok((index(&key.path)?, key.direction)),
        });
        let sort = sort.collect::<Result<_, _>>()?;

        Ok(Self {
            fields: used,
            scan,
            filter,
            columns: query.select.iter().map(|path| Column::new(path)).collect(),
            select,
            sort,
            offset: query.offset.unwrap_or(0),
            limit: query.limit,
        })
    }

    /// Returns the fields that the records need, with wildcards expanded.
    pub fn fields(&self) -> &[String] {
        &self.fields
    }

    /// Returns the limit to give to the resolver, which is the sum of the
    /// offset and the limit. It is `None` when the query has no limit, or when
    /// some languages could not represent the sum.
    pub fn resolver_limit(&self) -> Option<usize> {
        match self.limit? {
            0 => Some(0),
            limit => limit
                .checked_add(self.offset)
                .filter(|sum| *sum as u64 <= MAX_INTEGER),
        }
    }

    /// Filters and sorts the records, applies the offset and the limit, and
    /// selects. Records that tie keep their order.
    ///
    /// `records` is a JSON array. Each record groups its values by namespace,
    /// such as `{"params": {"slug": "a"}}`. Values that the query does not use
    /// are ignored.
    pub fn run(&self, records: &str) -> Result<Rows, Error> {
        let mut json = serde_json::Deserializer::from_str(records);
        let found = Records(self).deserialize(&mut json);
        let mut found = found
            .and_then(|found| json.end().map(|()| found))
            .map_err(|e| Error::new(format!("Invalid records: {e}")))?;

        found.sort_by(|a, b| {
            self.sort
                .iter()
                .map(|(i, direction)| compare(a[*i].as_ref(), b[*i].as_ref(), *direction))
                .find(|order| order.is_ne())
                .unwrap_or(Ordering::Equal)
        });
        let rows = found
            .iter()
            .skip(self.offset)
            .take(self.limit.unwrap_or(usize::MAX))
            .map(|values| self.select.iter().map(|s| self.value(s, values)).collect())
            .collect();
        Ok(Rows {
            columns: self.columns.clone(),
            rows,
        })
    }

    fn matches(&self, values: &Values) -> bool {
        self.scan.iter().all(|condition| {
            condition.matches(&|i, c| c.matches_param(param_text(values[i].as_ref()).as_deref()))
        }) && self
            .filter
            .iter()
            .all(|condition| condition.matches(&|i, c| c.matches(values[i].as_ref())))
    }

    fn value(&self, source: &Source, values: &Values) -> Option<Value> {
        match source {
            Source::Field(i) => values[*i].clone(),
            Source::Namespace(indexes) => {
                let present = indexes.iter().filter_map(|i| {
                    let (_, name) = self.fields[*i].split_once('.')?;
                    Some((name.to_owned(), values[*i].clone()?))
                });
                Some(Value::Object(present.collect()))
            }
        }
    }

    fn index(&self, namespace: &str, name: &str) -> Option<usize> {
        self.fields
            .iter()
            .position(|field| field.split_once('.') == Some((namespace, name)))
    }
}

fn check_field(field: &str) -> Result<(), Error> {
    let (namespace, name) = field.split_once('.').unwrap_or((field, ""));
    if NAMESPACES.contains(&namespace) && !matches!(name, "" | "*") {
        return Ok(());
    }
    Err(Error::new(format!(
        "Invalid resolver field '{field}'. Use a name in one of the namespaces {}, such as \
         'frontmatter.title'",
        NAMESPACES.join(", ")
    )))
}

fn unknown_field(path: &str, fields: &[String]) -> Error {
    let valid = fields.join(", ");
    Error::new(format!("Unknown field '{path}'. Valid fields: {valid}"))
}

/// Returns a param in the form that scans test. Unlike a param from a path, it
/// can be a number, or have accents in another form.
fn param_text(value: Option<&Value>) -> Option<Cow<'_, str>> {
    match value? {
        Value::Null => None,
        Value::String(text) => Some(compose(text)),
        value => Some(Cow::Owned(compose(&value.to_js_string()).into_owned())),
    }
}

// The types below read records straight into the values of the plan's fields.
// Records that do not match are dropped as they are read, so they never take
// up memory together.

/// Reads a list of records, and returns those that match.
struct Records<'a>(&'a RecordPlan);

impl<'de> DeserializeSeed<'de> for Records<'_> {
    type Value = Vec<Values>;

    fn deserialize<D: Deserializer<'de>>(self, json: D) -> Result<Self::Value, D::Error> {
        json.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for Records<'_> {
    type Value = Vec<Values>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a list of records")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut records: A) -> Result<Self::Value, A::Error> {
        let mut found = vec![];
        while let Some(values) = records.next_element_seed(Record(self.0))? {
            if self.0.matches(&values) {
                found.push(values);
            }
        }
        Ok(found)
    }
}

struct Record<'a>(&'a RecordPlan);

impl<'de> DeserializeSeed<'de> for Record<'_> {
    type Value = Values;

    fn deserialize<D: Deserializer<'de>>(self, json: D) -> Result<Values, D::Error> {
        json.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Record<'_> {
    type Value = Values;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a record, which is an object of namespaces")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut record: A) -> Result<Values, A::Error> {
        let mut values = vec![None; self.0.fields.len()];
        let find = |name: &str| NAMESPACES.into_iter().find(|namespace| *namespace == name);
        while let Some(namespace) = record.next_key_seed(Key(find))? {
            match namespace {
                Some(namespace) => record.next_value_seed(Namespace {
                    plan: self.0,
                    namespace,
                    values: &mut values,
                })?,
                None => {
                    record.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(values)
    }
}

/// Reads the fields of a namespace, which can be null when it has none.
struct Namespace<'a> {
    plan: &'a RecordPlan,
    namespace: &'static str,
    values: &'a mut Values,
}

impl<'de> DeserializeSeed<'de> for Namespace<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, json: D) -> Result<(), D::Error> {
        json.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Namespace<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "an object of fields in `{}`", self.namespace)
    }

    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<(), A::Error> {
        let find = |name: &str| self.plan.index(self.namespace, name);
        while let Some(index) = fields.next_key_seed(Key(find))? {
            match index {
                Some(index) => self.values[index] = Some(fields.next_value()?),
                None => {
                    fields.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(())
    }
}

/// Looks up an object's key without making a copy of it.
struct Key<F>(F);

impl<'de, T, F: FnOnce(&str) -> T> DeserializeSeed<'de> for Key<F> {
    type Value = T;

    fn deserialize<D: Deserializer<'de>>(self, json: D) -> Result<T, D::Error> {
        json.deserialize_str(self)
    }
}

impl<T, F: FnOnce(&str) -> T> Visitor<'_> for Key<F> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a name")
    }

    fn visit_str<E>(self, name: &str) -> Result<T, E> {
        Ok((self.0)(name))
    }
}

#[cfg(test)]
mod tests {
    use super::RecordPlan;
    use crate::{Keys, Query};

    fn plan(query: &str) -> RecordPlan {
        let fields = ["params.id", "frontmatter.n", "frontmatter.to"].map(String::from);
        let query: Query = serde_json::from_str(query).unwrap();
        RecordPlan::new(&fields, &query).unwrap()
    }

    #[test]
    fn values_do_not_change() {
        let plan = plan(r#"{ "select": ["frontmatter.n"] }"#);
        for value in [
            // Parsers that are fast but not exact get the last digit wrong
            "1700000059.4987845",
            "1e+21",
            "-0",
            r#"[null,true,{"b":"\"\u0001é🎉","a":[]}]"#,
        ] {
            let records = format!(r#"[{{"frontmatter":{{"n":{value}}}}}]"#);
            assert_eq!(
                plan.run(&records).unwrap().to_json(Keys::Path),
                format!(r#"[{{"frontmatter.n":{value}}}]"#)
            );
        }
    }

    #[test]
    fn malformed_records_are_errors() {
        let plan = plan(r#"{ "select": ["params.id"] }"#);
        for (records, expected) in [
            ("{}", "expected a list of records"),
            ("[1]", "expected a record"),
            (
                r#"[{"params":"a"}]"#,
                "expected an object of fields in `params`",
            ),
            (
                r#"[{"params":[]}]"#,
                "expected an object of fields in `params`",
            ),
            ("[] 1", "trailing characters"),
            ("[{}", "EOF"),
        ] {
            let error = plan.run(records).unwrap_err().message;
            assert!(error.contains(expected), "{records} gave {error}");
        }
        assert_eq!(plan.run(r#"[{"params":null},{}]"#).unwrap().len(), 2);
    }

    #[test]
    fn a_limit_that_json_cannot_represent_is_left_out() {
        let limit = |offset: u64, limit: u64| {
            plan(&format!(r#"{{ "offset": {offset}, "limit": {limit} }}"#)).resolver_limit()
        };
        let max = super::MAX_INTEGER;
        assert_eq!(limit(1, max - 1), Some(max as usize));
        assert_eq!(limit(1, max), None);
        assert_eq!(limit(u64::MAX, u64::MAX), None);
        assert_eq!(limit(u64::MAX, 0), Some(0));
    }
}
