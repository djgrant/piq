use crate::conditions::Stage;
use crate::{Conditions, Constraint};
use serde::{Deserialize, Serialize};

/// Which documents and values to return. The JSON form has the same fields.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Query {
    /// Conditions on path params, which are checked without opening files. A
    /// null places no constraint
    pub scan: Conditions,
    /// Conditions on frontmatter fields
    pub filter: Conditions,
    /// Paths to return, such as `params.slug` or `frontmatter.*`
    pub select: Vec<String>,
    /// Sort keys. Earlier keys take precedence.
    pub sort: Vec<SortKey>,
    /// The number of rows to leave out from the start, after sorting
    pub offset: Option<usize>,
    /// The number of rows to return, after sorting and the offset
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SortKey {
    pub path: String,
    #[serde(default)]
    pub direction: Direction,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    #[default]
    Asc,
    Desc,
}

impl Query {
    pub fn select(paths: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            select: paths.into_iter().map(Into::into).collect(),
            ..Self::default()
        }
    }

    /// Adds a constraint on a param. Earlier ones also have to match, even
    /// those on the same param.
    pub fn scan(mut self, param: impl Into<String>, constraint: Constraint) -> Self {
        self.add_scan(Conditions::field(param, constraint));
        self
    }

    /// Adds a constraint on a frontmatter field. Earlier ones also have to
    /// match, even those on the same field.
    pub fn filter(mut self, field: impl Into<String>, constraint: Constraint) -> Self {
        self.add_filter(Conditions::field(field, constraint));
        self
    }

    /// Like [`Query::scan`], for several params or a group.
    pub fn add_scan(&mut self, conditions: Conditions) {
        self.scan.add(conditions, Stage::Scan);
    }

    /// Like [`Query::filter`], for several fields or a group.
    pub fn add_filter(&mut self, conditions: Conditions) {
        self.filter.add(conditions, Stage::Filter);
    }

    pub fn sort(mut self, path: impl Into<String>, direction: Direction) -> Self {
        self.sort.push(SortKey {
            path: path.into(),
            direction,
        });
        self
    }

    pub fn offset(mut self, offset: usize) -> Self {
        self.offset = Some(offset);
        self
    }

    pub fn limit(mut self, limit: usize) -> Self {
        self.limit = Some(limit);
        self
    }
}
