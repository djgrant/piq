//! Applies queries to the records that a custom resolver fetched.

use crate::group::group_key;
use crate::plan::{
    check_constraints, check_limit_by, flatten, parse_search, wildcard_sort, Condition,
};
use crate::rows::Column;
use crate::search::Search;
use crate::unicode::compose;
use crate::value::compare;
use crate::{Direction, Error, Query, Rows, Value};
use serde::de::{self, DeserializeSeed, Deserializer, IgnoredAny, MapAccess, Visitor};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashMap;

const NAMESPACES: [&str; 4] = ["params", "frontmatter", "body", "file"];

/// The field that a search looks in for the body.
const BODY: &str = "body.raw";

/// The largest integer that every language can read from JSON exactly.
const MAX_INTEGER: u64 = (1 << 53) - 1;

/// A query that is ready to run on the records of a custom resolver.
///
/// Pass [`RecordPlan::run`] every record that might match. It filters, sorts and
/// selects them.
///
/// ```
/// # fn main() -> Result<(), piq_core::Error> {
/// use piq_core::{Constraint, Keys, Query, RecordPlan, Value};
///
/// let fields = ["params.id", "frontmatter.from"].map(String::from);
/// let query = Query::select(["params.id"])
///     .filter("from", Constraint::equals(Value::String("sam".into())));
/// let plan = RecordPlan::new(&fields, &query, false)?;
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
    /// The fields that the query uses. The indexes in the other properties refer
    /// to this list
    fields: Vec<String>,
    scan: Vec<Condition>,
    filter: Vec<Condition>,
    /// Has no terms when the resolver does the search
    search: Search,
    columns: Vec<Column>,
    /// The source of each column
    select: Vec<Source>,
    sort: Vec<(usize, Direction)>,
    per_group: usize,
    summary: Option<crate::Summary>,
    limit_fields: Vec<usize>,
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

// Decode each record directly into the accumulator. A count over a large
// resolver response should not allocate a second copy of the entire input.
struct Records<'a, F>(F, &'a mut Option<Error>, &'a [String]);
impl<'de, F: FnMut(Values) -> Result<(), Error>> serde::de::Visitor<'de> for Records<'_, F> {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a sequence of records")
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(mut self, mut seq: A) -> Result<(), A::Error> {
        let projection = Projection::new(self.2);
        while let Some(record) = seq.next_element_seed(&projection)? {
            if let Err(error) = (self.0)(record) {
                *self.1 = Some(error);
                return Err(serde::de::Error::custom("query failed"));
            }
        }
        Ok(())
    }
}

impl RecordPlan {
    /// Prepares a query. `fields` lists the full path of every field that the
    /// resolver has, such as `frontmatter.from`. A query that uses any other
    /// field is an error.
    ///
    /// `resolver_searches` is whether the resolver applies the search of the query
    /// itself. Piq then leaves it out, as it cannot check the result of another
    /// search. Otherwise, a search is an error when `fields` has no `body.raw`.
    pub fn new(fields: &[String], query: &Query, resolver_searches: bool) -> Result<Self, Error> {
        for field in fields {
            check_field(field)?;
        }
        let summary = crate::Summary::new(query, false)?;
        let source = summary.as_ref().map(|s| s.source(query));
        let query = source.as_ref().unwrap_or(query);
        check_constraints(query)?;
        check_limit_by(query)?;
        let mut search = parse_search(query)?;
        if resolver_searches {
            search = Search::default();
        }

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

        let select = query.selection().map(|path| {
            // Only a whole namespace has a wildcard, so `frontmatter.a.*` is unknown
            let Some((namespace, "*")) = path.split_once('.') else {
                return Ok(Source::Field(index(path)?));
            };
            let matching = fields
                .iter()
                .filter(|field| field.split_once('.').is_some_and(|(n, _)| n == namespace));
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
        let sort = query.sort.iter().map(|key| {
            wildcard_sort(&key.path)?;
            Ok((index(&key.path)?, key.direction))
        });
        let sort = sort.collect::<Result<_, Error>>()?;
        let limit_fields = query.limit_fields().iter().map(|path| index(path));
        let limit_fields = limit_fields.collect::<Result<_, _>>()?;
        if !search.is_empty() {
            if !fields.iter().any(|field| field == BODY) {
                return Err(Error::new(format!(
                    "Cannot search, as the resolver has no '{BODY}' field. Add it, or set \
                     `searches` to true if the resolver does its own search"
                )));
            }
            for field in fields.iter().filter(|field| is_searched(field)) {
                if !used.contains(field) {
                    used.push(field.clone());
                }
            }
        }

        Ok(Self {
            fields: used,
            scan,
            filter,
            search,
            columns: query.select.iter().map(|path| Column::new(path)).collect(),
            select,
            sort,
            limit_fields,
            per_group: query.limit_by.as_ref().map_or(0, |l| l.limit),
            summary,
            offset: query.offset.unwrap_or(0),
            limit: query.limit,
        })
    }

    /// Returns the fields that the records need, with wildcards expanded. This
    /// includes every field that piq searches.
    pub fn fields(&self) -> &[String] {
        &self.fields
    }

    /// Returns the limit to give to the resolver, which is the sum of the
    /// offset and the limit. It is `None` when the query has no limit or has
    /// group fields, when piq has to search the records, or when some languages
    /// could not represent the sum.
    pub fn resolver_limit(&self) -> Option<usize> {
        // A resolver cannot know how many of its records piq will leave out, because
        // they do not contain the search or repeat the values of the group fields
        if !self.search.is_empty() || !self.limit_fields.is_empty() {
            return None;
        }
        match self.limit? {
            0 => Some(0),
            limit => limit
                .checked_add(self.offset)
                .filter(|sum| *sum as u64 <= MAX_INTEGER),
        }
    }

    /// Filters, searches and sorts the records, applies per-group limits, applies the offset and the limit, and selects. Records
    /// that tie keep their order.
    ///
    /// `records` is a JSON array. Each record groups its values by namespace,
    /// such as `{"params": {"slug": "a"}}`. Values that the query does not use
    /// are ignored. When piq searches, a record that passes the scan and the
    /// filter but has no body is an error.
    pub fn run(&self, records: &str) -> Result<Rows, Error> {
        if let Some(summary) = self.summary.as_ref().filter(|s| s.zero_limit()) {
            return summary.groups().finish();
        }
        let mut input = serde_json::Deserializer::from_str(records);
        let mut groups = self.summary.as_ref().map(|s| s.groups());
        let mut found: Vec<Values> = vec![];
        let mut query_error = None;
        let visit = Records(
            |values: Values| {
                if self.matches(&values) && self.contains_search(&values)? {
                    if let Some(groups) = &mut groups {
                        groups.push(|i| self.value(&self.select[i], &values))?;
                    } else {
                        found.push(values);
                    }
                }
                Ok(())
            },
            &mut query_error,
            &self.fields,
        );
        serde::Deserializer::deserialize_seq(&mut input, visit)
            .and_then(|_| input.end())
            .map_err(|e| {
                query_error.unwrap_or_else(|| Error::new(format!("Invalid records: {e}")))
            })?;

        if let Some(groups) = groups {
            return groups.finish();
        }
        found.sort_by(|a, b| {
            self.sort
                .iter()
                .map(|(i, direction)| compare(a[*i].as_ref(), b[*i].as_ref(), *direction))
                .find(|order| order.is_ne())
                .unwrap_or(Ordering::Equal)
        });
        if !self.limit_fields.is_empty() {
            let mut seen = HashMap::new();
            found.retain(|values| {
                crate::group::admit(
                    &mut seen,
                    group_key(self.limit_fields.iter().map(|i| values[*i].as_ref())),
                    self.per_group,
                )
            });
        }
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

    /// Searches a record. It has to have a body, even when the search finds
    /// everything in the other fields, so that a resolver that forgets the body
    /// always gets an error.
    fn contains_search(&self, values: &Values) -> Result<bool, Error> {
        if self.search.is_empty() {
            return Ok(true);
        }
        let mut missing = self.search.start();
        for (field, value) in self.fields.iter().zip(values) {
            if field == BODY {
                let Some(Value::String(body)) = value else {
                    return Err(Error::new(format!(
                        "Cannot search a record without text in '{BODY}'. Return the body, or empty \
                         text if there is none"
                    )));
                };
                missing.look_in(body);
            } else if field.starts_with("params.") {
                if let Some(param) = param_text(value.as_ref()) {
                    missing.look_in_param(&param);
                }
            } else if let (true, Some(value)) = (is_searched(field), value) {
                missing.look_in_value(value);
            }
        }
        Ok(missing.is_empty())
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
}

/// Returns whether a search looks in a field.
fn is_searched(field: &str) -> bool {
    field == BODY || field.starts_with("params.") || field.starts_with("frontmatter.")
}

fn check_field(field: &str) -> Result<(), Error> {
    let (namespace, name) = field.split_once('.').unwrap_or((field, ""));
    if NAMESPACES.contains(&namespace) && !name.is_empty() && !field.ends_with(".*") {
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

// Resolve names once per query. Each record goes straight into the slots
// used by the plan, without building maps for the record or its namespaces.
struct Projection<'a> {
    namespaces: [HashMap<&'a str, usize>; NAMESPACES.len()],
    width: usize,
}

// Borrow plain keys from the input. Escaped names need an owned string.
#[derive(serde::Deserialize)]
struct Name<'a>(#[serde(borrow)] Cow<'a, str>);

impl<'a> Projection<'a> {
    fn new(fields: &'a [String]) -> Self {
        let mut namespaces = std::array::from_fn(|_| HashMap::new());
        for (slot, path) in fields.iter().enumerate() {
            let (namespace, name) = path.split_once('.').unwrap();
            let i = NAMESPACES.iter().position(|n| *n == namespace).unwrap();
            namespaces[i].insert(name, slot);
        }
        Self {
            namespaces,
            width: fields.len(),
        }
    }
}

impl<'de> DeserializeSeed<'de> for &Projection<'_> {
    type Value = Values;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Values, D::Error> {
        d.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for &Projection<'_> {
    type Value = Values;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a record, which is an object of namespaces")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Values, M::Error> {
        let mut values = vec![None; self.width];
        let mut seen = [false; NAMESPACES.len()];
        while let Some(Name(name)) = map.next_key()? {
            let Some(i) = NAMESPACES.iter().position(|n| *n == name) else {
                map.next_value::<IgnoredAny>()?;
                continue;
            };
            if seen[i] {
                return Err(de::Error::duplicate_field(NAMESPACES[i]));
            }
            seen[i] = true;
            map.next_value_seed(Namespace {
                slots: &self.namespaces[i],
                values: &mut values,
            })?;
        }
        Ok(values)
    }
}

struct Namespace<'a> {
    slots: &'a HashMap<&'a str, usize>,
    values: &'a mut Values,
}

impl<'de> DeserializeSeed<'de> for Namespace<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Namespace<'_> {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a map or null")
    }

    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<(), M::Error> {
        while let Some(Name(name)) = map.next_key()? {
            if let Some(&slot) = self.slots.get(name.as_ref()) {
                self.values[slot] = Some(map.next_value()?);
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::RecordPlan;
    use crate::{Keys, Query};

    fn plan(query: &str) -> RecordPlan {
        let fields = ["params.id", "frontmatter.n", "frontmatter.to"].map(String::from);
        let query: Query = serde_json::from_str(query).unwrap();
        RecordPlan::new(&fields, &query, false).unwrap()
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
    fn reads_escaped_keys_and_skips_unselected_values() {
        let plan = plan(r#"{ "select": ["params.id"] }"#);
        let rows = plan.run(r#"[{"par\u0061ms":{"\u0069d":"a","other":[{"x":1}]},"body":{"raw":"ignored"}},{"params":{"id":null}},{}]"#).unwrap();
        assert_eq!(rows.to_json(Keys::Name), r#"[{"id":"a"},{"id":null},{}]"#);
    }

    #[test]
    fn malformed_records_are_errors() {
        let plan = plan(r#"{ "select": ["params.id"] }"#);
        for (records, expected) in [
            ("{}", "expected a sequence"),
            ("[1]", "expected a record"),
            ("[[{},{},{},{}]]", "expected a record"),
            (r#"[{"params":"a"}]"#, "expected a map"),
            (r#"[{"params":[]}]"#, "expected a map"),
            (r#"[{"body":42}]"#, "expected a map"),
            (r#"[{"params":null,"params":{}}]"#, "duplicate field"),
            ("[] 1", "trailing characters"),
            ("[{}", "EOF"),
        ] {
            let error = plan.run(records).unwrap_err().message;
            assert!(error.contains(expected), "{records} gave {error}");
        }
        let valid = r#"[{"params":null},{},{"other":[1]}]"#;
        assert_eq!(plan.run(valid).unwrap().len(), 3);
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
