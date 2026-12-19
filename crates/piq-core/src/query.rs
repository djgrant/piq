use crate::Constraint;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Which documents and values to return. The JSON form has the same fields.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Query {
    /// Constraints on path params, which are checked without opening files. A
    /// null places no constraint
    pub scan: IndexMap<String, Constraint>,
    /// Constraints on frontmatter fields
    pub filter: IndexMap<String, Constraint>,
    /// Paths to return, such as `params.slug` or `frontmatter.*`
    pub select: Vec<String>,
    /// Sort keys. Earlier keys take precedence.
    pub sort: Vec<SortKey>,
    /// The number of rows to return, after sorting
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

    pub fn scan(mut self, param: impl Into<String>, constraint: Constraint) -> Self {
        self.scan.insert(param.into(), constraint);
        self
    }

    pub fn filter(mut self, field: impl Into<String>, constraint: Constraint) -> Self {
        self.filter.insert(field.into(), constraint);
        self
    }

    pub fn sort(mut self, path: impl Into<String>, direction: Direction) -> Self {
        self.sort.push(SortKey {
            path: path.into(),
            direction,
        });
        self
    }

    pub fn limit(mut self, limit: usize) -> Self {
        self.limit = Some(limit);
        self
    }
}
