//! The names that a collection's queries may use.

use crate::Result;
use piq_config::CollectionEntry;
use piq_core::{Field, Query};

/// Names by the flag that takes them. `None` when they are not known.
pub struct Paths {
    pub scan: Option<Vec<String>>,
    pub filter: Option<Vec<Field>>,
    pub select: Option<Vec<String>>,
}

impl Paths {
    pub fn of(entry: &CollectionEntry) -> Result<Self> {
        Ok(match entry {
            CollectionEntry::Files(files) => Self {
                scan: Some(files.params()?),
                filter: files.fields.clone(),
                select: Some(files.select_paths()?),
            },
            CollectionEntry::Host(host) => Self {
                scan: host.scan.clone(),
                filter: host.filter.clone(),
                select: host.select.clone(),
            },
        })
    }

    /// Rejects paths the collection does not have, as a typo would otherwise
    /// give an empty column.
    pub fn check(&self, query: &Query) -> Result<()> {
        let Some(valid) = &self.select else {
            return Ok(());
        };
        let is_valid = |path: &str| {
            let namespace = path
                .split_once('.')
                .map_or(path, |(namespace, _)| namespace);
            let wildcard = format!("{namespace}.*");
            valid.iter().any(|v| v == path || *v == wildcard)
                || (path == wildcard
                    && valid
                        .iter()
                        .any(|v| v.starts_with(&format!("{namespace}."))))
        };
        let summary = piq_core::Summary::new(query, false)?;
        let select = query.selection().map(|p| ("select", p));
        let inputs = summary
            .iter()
            .flat_map(|s| s.paths.iter().map(|p| ("summary", p.as_str())));
        let sort = query
            .sort
            .iter()
            .filter(|_| summary.is_none())
            .map(|key| ("sort", key.path.as_str()));
        let unique = query
            .limit_fields()
            .iter()
            .map(|path| ("limit-by", path.as_str()));
        match sort
            .chain(unique)
            .chain(select)
            .chain(inputs)
            .find(|(_, path)| !is_valid(path))
        {
            Some((flag, path)) => {
                let valid = valid.join(", ");
                Err(format!("Unknown {flag} path '{path}'. Valid paths: {valid}").into())
            }
            None => Ok(()),
        }
    }
}
