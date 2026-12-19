//! Turns the names in a query into indexes the engine can use directly.

use crate::path_pattern::PathPattern;
use crate::rows::Column;
use crate::{BodyPart, Collection, Constraint, Direction, Error, Query};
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

/// A query that is ready to run against a collection.
#[derive(Clone)]
pub struct Plan {
    /// The directory to search
    pub(crate) dir: PathBuf,
    /// The base as the collection gives it, which starts every `file.path`
    pub(crate) base: String,
    pub(crate) pattern: PathPattern,
    pub(crate) scan: Vec<(usize, Constraint)>,
    /// Set when a scan needs a param that the pattern does not have
    pub(crate) matches_nothing: bool,
    /// Frontmatter keys to read, followed by their constraints if any
    pub(crate) keys: Vec<(String, Option<Constraint>)>,
    pub(crate) columns: Vec<Column>,
    /// The source of each column
    pub(crate) select: Vec<Field>,
    pub(crate) sort: Vec<(Field, Direction)>,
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
        for (stage, constraints) in [("scan", &query.scan), ("filter", &query.filter)] {
            for (name, constraint) in constraints {
                constraint.check().map_err(|problem| {
                    Error::new(format!("Invalid {stage} for '{name}'. {problem}."))
                })?;
            }
        }
        let mut keys: Vec<(String, Option<Constraint>)> = query
            .filter
            .iter()
            .map(|(k, c)| (k.clone(), Some(c.for_field())))
            .collect();

        let mut scan = vec![];
        let mut matches_nothing = false;
        for (name, constraint) in &query.scan {
            let Some(constraint) = constraint.for_param() else {
                continue;
            };
            match pattern.params.iter().position(|p| p == name) {
                Some(index) => scan.push((index, constraint)),
                None => matches_nothing |= !constraint.matches_param(None),
            }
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
            matches_nothing,
            keys,
            columns,
            select,
            sort,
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

fn resolve(
    path: &str,
    pattern: &PathPattern,
    keys: &mut Vec<(String, Option<Constraint>)>,
) -> Field {
    let (namespace, name) = path.split_once('.').unwrap_or((path, ""));
    match (namespace, name) {
        ("params", "*") => Field::AllParams,
        ("params", name) => pattern
            .params
            .iter()
            .position(|p| p == name)
            .map_or(Field::Unknown, Field::Param),
        ("frontmatter", "*") => Field::AllFrontmatter,
        ("frontmatter", name) => {
            let index = keys.iter().position(|(k, _)| k == name).unwrap_or_else(|| {
                keys.push((name.to_owned(), None));
                keys.len() - 1
            });
            Field::Frontmatter(index)
        }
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
