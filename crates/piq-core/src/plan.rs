//! Turns the names in a query into indexes the engine can use directly.

use crate::conditions::Stage;
use crate::path_pattern::PathPattern;
use crate::rows::Column;
use crate::{BodyPart, Collection, Conditions, Constraint, Direction, Error, Query};
use std::path::{Path, PathBuf};

/// Where a value comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Field {
    /// Index into [`PathPattern::params`]
    Param(usize),
    AllParams,
    /// Index into [`Plan::keys`]
    Frontmatter(usize),
    AllFrontmatter,
    FilePath,
    AllFile,
    Body(BodyPart),
    AllBody,
    /// A name the collection does not have, which is missing from every row
    Unknown,
}

/// A frontmatter key to read, and the constraints that all have to match it.
pub(crate) type Key = (String, Vec<Constraint>);

/// [`Conditions`] with indexes instead of names.
#[derive(Debug, Clone)]
pub(crate) enum Condition {
    Test(usize, Constraint),
    Any(Vec<Condition>),
    All(Vec<Condition>),
}

impl Condition {
    /// Evaluates the condition, given a function that runs one test.
    pub fn matches(&self, test: &impl Fn(usize, &Constraint) -> bool) -> bool {
        match self {
            Self::Test(index, constraint) => test(*index, constraint),
            Self::Any(items) => items.iter().any(|item| item.matches(test)),
            Self::All(items) => items.iter().all(|item| item.matches(test)),
        }
    }
}

/// A query that is ready to run against a collection.
#[derive(Clone)]
pub struct Plan {
    /// The directory to search
    pub(crate) dir: PathBuf,
    /// The base as the collection gives it, which starts every `file.path`
    pub(crate) base: String,
    pub(crate) pattern: PathPattern,
    /// The tests of params that always have to match
    pub(crate) scan: Vec<(usize, Constraint)>,
    /// The rest of the scan, which also has to match
    pub(crate) scan_groups: Vec<Condition>,
    /// Frontmatter keys to read, with the tests that always have to match
    pub(crate) keys: Vec<Key>,
    /// The rest of the filter, which also has to match
    pub(crate) filter_groups: Vec<Condition>,
    pub(crate) columns: Vec<Column>,
    /// The source of each column
    pub(crate) select: Vec<Field>,
    pub(crate) sort: Vec<(Field, Direction)>,
    pub(crate) offset: usize,
    pub(crate) limit: Option<usize>,
    /// The body parts the collection exposes
    pub(crate) body: Vec<BodyPart>,
    /// Whether bodies may be read after the other values
    pub(crate) may_defer_bodies: bool,
    pub(crate) threads: usize,
}

impl Plan {
    /// Prepares a query. A relative `base` starts at `root`.
    pub fn new(root: &Path, collection: &Collection, query: &Query) -> Result<Self, Error> {
        let pattern = PathPattern::parse(&collection.path)?;
        for (stage, conditions) in [(Stage::Scan, &query.scan), (Stage::Filter, &query.filter)] {
            conditions.check(stage).map_err(Error::new)?;
        }

        let found = flatten(&query.scan, &mut |name, constraint| {
            // With `not`, a typo in the name would match every file
            let index = pattern.params.iter().position(|p| p == name);
            let index = index.ok_or_else(|| {
                let valid = pattern.params.join(", ");
                Error::new(format!(
                    "Unknown scan param '{name}'. Valid params: {valid}"
                ))
            })?;
            let constraint = constraint.for_param();
            Ok(constraint.map(|constraint| Condition::Test(index, constraint)))
        })?;
        let (scan, scan_groups) = split_tests(found);

        let mut keys = vec![];
        let found = flatten(&query.filter, &mut |name, constraint| {
            let index = key_index(name, &mut keys);
            Ok(Some(Condition::Test(index, constraint.for_field())))
        })?;
        let (tests, filter_groups) = split_tests(found);
        for (index, constraint) in tests {
            keys[index].1.push(constraint);
        }

        let select = query
            .select
            .iter()
            .map(|path| resolve(path, &pattern, &mut keys))
            .collect();
        let columns = query.select.iter().map(|path| Column::new(path)).collect();
        let sort = query
            .sort
            .iter()
            .map(|key| match resolve(&key.path, &pattern, &mut keys) {
                _ if key.path.ends_with(".*") => Err(Error::new(format!(
                    "Cannot sort by a wildcard: {}",
                    key.path
                ))),
                field => Ok((field, key.direction)),
            })
            .collect::<Result<_, _>>()?;

        Ok(Self {
            dir: root.join(&collection.base),
            base: collection.base.clone(),
            pattern,
            scan,
            scan_groups,
            keys,
            filter_groups,
            columns,
            select,
            sort,
            offset: query.offset.unwrap_or(0),
            limit: query.limit,
            body: collection.body.clone(),
            may_defer_bodies: true,
            threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
        })
    }

    /// Sets how many threads may read files. Defaults to the number of cores.
    pub fn threads(mut self, threads: usize) -> Self {
        self.threads = threads;
        self
    }
}

/// Turns a name and a constraint into a test. Returns `None` when there is
/// nothing to test.
type Prepare<'a> = dyn FnMut(&str, &Constraint) -> Result<Option<Condition>, Error> + 'a;

/// Converts conditions to a list that all has to match. A test that always has
/// to match is in the list itself, and never inside a group.
fn flatten(conditions: &Conditions, prepare: &mut Prepare) -> Result<Vec<Condition>, Error> {
    let mut found = vec![];
    match conditions {
        Conditions::Fields(fields) => {
            for (name, constraint) in fields {
                found.extend(prepare(name, constraint)?);
            }
        }
        Conditions::All(items) => {
            for item in items {
                found.extend(flatten(item, prepare)?);
            }
        }
        Conditions::Any(items) if items.len() == 1 => return flatten(&items[0], prepare),
        Conditions::Any(items) => {
            let items = items.iter().map(|item| {
                let mut all = flatten(item, prepare)?;
                Ok(match all.len() {
                    1 => all.remove(0),
                    _ => Condition::All(all),
                })
            });
            found.push(Condition::Any(items.collect::<Result<_, _>>()?));
        }
    }
    Ok(found)
}

/// Separates the tests in a list from the groups.
fn split_tests(conditions: Vec<Condition>) -> (Vec<(usize, Constraint)>, Vec<Condition>) {
    let (mut tests, mut groups) = (vec![], vec![]);
    for condition in conditions {
        match condition {
            Condition::Test(index, constraint) => tests.push((index, constraint)),
            group => groups.push(group),
        }
    }
    (tests, groups)
}

/// Returns the index of a key, which is added if it is new.
fn key_index(name: &str, keys: &mut Vec<Key>) -> usize {
    keys.iter().position(|(k, _)| k == name).unwrap_or_else(|| {
        keys.push((name.to_owned(), vec![]));
        keys.len() - 1
    })
}

fn resolve(path: &str, pattern: &PathPattern, keys: &mut Vec<Key>) -> Field {
    let (namespace, name) = path.split_once('.').unwrap_or((path, ""));
    match (namespace, name) {
        ("params", "*") => Field::AllParams,
        ("params", name) => pattern
            .params
            .iter()
            .position(|p| p == name)
            .map_or(Field::Unknown, Field::Param),
        ("frontmatter", "*") => Field::AllFrontmatter,
        ("frontmatter", name) => Field::Frontmatter(key_index(name, keys)),
        ("file", "path") => Field::FilePath,
        ("file", "*") => Field::AllFile,
        ("body", "*") => Field::AllBody,
        ("body", name) => BodyPart::ALL
            .into_iter()
            .find(|part| part.name() == name)
            .map_or(Field::Unknown, Field::Body),
        _ => Field::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::Plan;
    use crate::{Collection, Query};

    /// Only tests in `keys` can reject a document before all of it is parsed,
    /// and only tests in `scan` can limit which directories are listed.
    #[test]
    fn tests_that_always_have_to_match_are_not_in_groups() {
        let plan = |query: &str| {
            let query: Query = serde_json::from_str(query).unwrap();
            Plan::new("/".as_ref(), &Collection::new("", "{a}/{b}.md"), &query).unwrap()
        };
        let plain = plan(r#"{ "scan": { "a": 1, "b": 2 }, "filter": { "c": 3, "d": 4 } }"#);
        let groups = plan(
            r#"{
                "scan": { "all": [{ "a": 1 }, { "any": [{ "b": 2 }] }] },
                "filter": { "all": [{ "all": [{ "c": 3 }] }, { "any": [{ "d": 4 }] }] }
            }"#,
        );
        assert_eq!((&groups.scan, &groups.keys), (&plain.scan, &plain.keys));
        assert!(groups.scan_groups.is_empty() && groups.filter_groups.is_empty());

        let both = plan(r#"{ "filter": { "all": [{ "c": 3 }, { "c": 4 }] } }"#);
        assert_eq!(both.keys[0].1.len(), 2);
    }
}
