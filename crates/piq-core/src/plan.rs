//! Turns the names in a query into indexes the engine can use directly.

use crate::conditions::Stage;
use crate::path_pattern::PathPattern;
use crate::rows::Column;
use crate::search::Search;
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

/// A frontmatter key to read, and its constraints, which all have to match.
pub(crate) type Key = (String, Vec<Constraint>);

/// [`Conditions`] with indexes instead of names. In a [`Plan`], these are
/// indexes into [`PathPattern::params`] in a scan, and into [`Plan::keys`] in a
/// filter.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Condition {
    Test(usize, Constraint),
    Any(Vec<Condition>),
    All(Vec<Condition>),
}

impl Condition {
    /// Returns whether the condition matches. `test` receives an index and the
    /// constraint to test its value with.
    pub fn matches(&self, test: &impl Fn(usize, &Constraint) -> bool) -> bool {
        self.decide(&|index, constraint| Some(test(index, constraint))) == Some(true)
    }

    /// Returns whether the condition matches when only some values are known.
    /// `test` returns `None` for a value that is not known, and the result is
    /// `None` when the known values do not decide it.
    pub fn decide(&self, test: &impl Fn(usize, &Constraint) -> Option<bool>) -> Option<bool> {
        let (items, decisive) = match self {
            Self::Test(index, constraint) => return test(*index, constraint),
            Self::Any(items) => (items, true),
            Self::All(items) => (items, false),
        };
        let mut decided = true;
        for item in items {
            match item.decide(test) {
                Some(result) if result == decisive => return Some(decisive),
                Some(_) => {}
                None => decided = false,
            }
        }
        decided.then_some(!decisive)
    }

    /// Calls `visit` with the index of each test, including those in groups.
    pub fn for_each_index(&self, visit: &mut impl FnMut(usize)) {
        match self {
            Self::Test(index, _) => visit(*index),
            Self::Any(items) | Self::All(items) => {
                items.iter().for_each(|item| item.for_each_index(visit));
            }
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
    /// Conditions on params, which all have to match
    pub(crate) scan: Vec<Condition>,
    /// Frontmatter keys to read, with the tests that always have to match
    pub(crate) keys: Vec<Key>,
    /// The groups in the filter, which also have to match
    pub(crate) filter_groups: Vec<Condition>,
    pub(crate) search: Search,
    pub(crate) columns: Vec<Column>,
    /// The source of each column
    pub(crate) select: Vec<Field>,
    pub(crate) sort: Vec<(Field, Direction)>,
    /// The fields whose values must be unique. Empty when all rows are kept
    pub(crate) per_group: usize,
    pub(crate) summary: Option<crate::Summary>,
    pub(crate) unique: Vec<Field>,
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
        let summary = crate::Summary::new(query, true)?;
        let source = summary.as_ref().map(|s| s.source(query));
        let query = source.as_ref().unwrap_or(query);
        check_constraints(query)?;
        let search = parse_search(query)?;
        check_limit_by(query)?;

        let mut scan = flatten(&query.scan, &mut |name, constraint| {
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
        // A single test is cheaper than a group, and can rule out the path first
        scan.sort_by_key(|condition| !matches!(condition, Condition::Test(..)));

        let mut keys = vec![];
        let found = flatten(&query.filter, &mut |name, constraint| {
            let index = key_index(name, &mut keys);
            Ok(Some(Condition::Test(index, constraint.for_field())))
        })?;
        let mut filter_groups = vec![];
        for condition in found {
            match condition {
                Condition::Test(index, constraint) => keys[index].1.push(constraint),
                group => filter_groups.push(group),
            }
        }

        let select: Vec<_> = query
            .selection()
            .map(|path| resolve(path, &pattern, &mut keys))
            .collect();
        if summary.is_some() {
            for (path, field) in query.select.iter().zip(&select) {
                if *field == Field::Unknown {
                    return Err(Error::new(format!("Unknown summary path '{path}'")));
                }
            }
        }
        let columns = query.select.iter().map(|path| Column::new(path)).collect();
        let sort = query
            .sort
            .iter()
            .map(|key| {
                wildcard_sort(&key.path)?;
                Ok((resolve(&key.path, &pattern, &mut keys), key.direction))
            })
            .collect::<Result<_, Error>>()?;
        let unique = query.limit_fields().iter().map(|path| {
            match resolve(path, &pattern, &mut keys) {
                // With a typo in the name, every row would have the same value
                Field::Unknown => Err(Error::new(format!("Unknown limitBy field '{path}'"))),
                field => Ok(field),
            }
        });
        let unique = unique.collect::<Result<_, _>>()?;

        Ok(Self {
            dir: root.join(&collection.base),
            base: collection.base.clone(),
            pattern,
            scan,
            keys,
            filter_groups,
            search,
            columns,
            select,
            sort,
            unique,
            per_group: query.limit_by.as_ref().map_or(0, |l| l.limit),
            summary,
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

/// Checks the rules for constraints and groups that the types do not enforce.
pub(crate) fn check_constraints(query: &Query) -> Result<(), Error> {
    for (stage, conditions) in [(Stage::Scan, &query.scan), (Stage::Filter, &query.filter)] {
        conditions.check(stage).map_err(Error::new)?;
    }
    Ok(())
}

/// Returns the search of a query, which has no terms when the query has none.
pub(crate) fn parse_search(query: &Query) -> Result<Search, Error> {
    let search = query.search.as_deref().map(Search::parse);
    search.unwrap_or(Ok(Search::default())).map_err(Error::new)
}

/// Returns an error if a sort key is a wildcard.
pub(crate) fn wildcard_sort(path: &str) -> Result<(), Error> {
    match path.ends_with(".*") {
        true => Err(Error::new(format!("Cannot sort by a wildcard: {path}"))),
        false => Ok(()),
    }
}

/// Checks the unique fields of a query, apart from whether the names exist.
pub(crate) fn check_limit_by(query: &Query) -> Result<(), Error> {
    let Some(limit) = &query.limit_by else {
        return Ok(());
    };
    if limit.fields.is_empty() || limit.limit == 0 {
        return Err(Error::new("limitBy requires fields and a positive integer"));
    }
    if query.sort.is_empty() {
        return Err(Error::new(
            "limitBy keeps the first row for each value, so the query needs a sort to say which \
             row is the first",
        ));
    }
    for path in query.limit_fields() {
        let name = path.split_once('.').map_or("", |(_, name)| name);
        if name.is_empty() || path.ends_with(".*") {
            return Err(Error::new(format!(
                "limitBy needs the path of a field, such as 'params.slug', got: '{path}'"
            )));
        }
    }
    Ok(())
}

/// Turns a name and a constraint into a test. Returns `None` when there is
/// nothing to test.
pub(crate) type Prepare<'a> = dyn FnMut(&str, &Constraint) -> Result<Option<Condition>, Error> + 'a;

/// Converts conditions to a list in which every item has to match. A test that
/// always has to match is an item of this list, and never inside a group.
pub(crate) fn flatten(
    conditions: &Conditions,
    prepare: &mut Prepare,
) -> Result<Vec<Condition>, Error> {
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

/// Returns the index of a key, and adds the key if it is new.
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
    /// and only tests directly in `scan` can limit which directories are listed.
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
        assert!(groups.filter_groups.is_empty());

        let both = plan(r#"{ "filter": { "all": [{ "c": 3 }, { "c": 4 }] } }"#);
        assert_eq!(both.keys[0].1.len(), 2);
    }
}
