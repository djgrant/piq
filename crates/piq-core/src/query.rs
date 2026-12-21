use crate::search::Search;
use crate::{Conditions, Constraint};
use serde::{Deserialize, Deserializer, Serialize};

/// Which documents and values to return. The JSON form has the same fields.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Query {
    /// Conditions on path params, which are checked without opening files. A
    /// null places no constraint
    pub scan: Conditions,
    /// Conditions on frontmatter fields
    pub filter: Conditions,
    /// Words that a document has to contain in its params, its frontmatter or its
    /// body, such as `door code`. Double quotes find a phrase
    #[serde(
        deserialize_with = "present_text",
        skip_serializing_if = "Option::is_none"
    )]
    pub search: Option<String>,
    /// Paths to return, such as `params.slug` or `frontmatter.*`
    pub select: Vec<String>,
    /// Sort keys. Earlier keys take precedence.
    pub sort: Vec<SortKey>,
    #[serde(
        rename = "limitBy",
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub limit_by: Option<LimitBy>,
    #[serde(rename = "groupBy", skip_serializing_if = "Vec::is_empty")]
    pub group_by: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub aggregates: Vec<crate::Aggregate>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub having: Option<Conditions>,
    /// The number of rows to leave out from the start, after sorting
    pub offset: Option<usize>,
    /// The number of rows to return, after sorting and the offset
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LimitBy {
    pub fields: Vec<String>,
    pub limit: usize,
}

fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// Rejects null. Ignoring it would return documents that a search leaves out.
fn present_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    String::deserialize(deserializer).map(Some)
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

pub fn split_alias(input: &str) -> (Option<&str>, &str) {
    match input.split_once('=') {
        Some((alias, path)) if !alias.contains('.') => (Some(alias), path),
        _ => (None, input),
    }
}

impl Query {
    pub fn check_selection(&self, flat: bool) -> Result<(), crate::Error> {
        let mut names = std::collections::HashSet::new();
        let mut wildcard = false;
        let mut aliased = false;
        for field in &self.select {
            let (alias, path) = split_alias(field);
            wildcard |= path.ends_with(".*");
            aliased |= alias.is_some();
            let name = alias.unwrap_or_else(|| {
                if flat {
                    path.rsplit('.').next().unwrap()
                } else {
                    path
                }
            });
            if alias.is_some_and(|a| a.is_empty() || a == "*" || !path.contains('.'))
                || (wildcard && aliased)
                || (!names.insert(name) && (flat || aliased))
            {
                return Err(crate::Error::new(format!(
                    "Duplicate or invalid output name '{name}'"
                )));
            }
        }
        Ok(())
    }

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
        self.scan.add(conditions);
    }

    /// Like [`Query::filter`], for several fields or a group.
    pub fn add_filter(&mut self, conditions: Conditions) {
        self.filter.add(conditions);
    }

    /// Adds a text search. Earlier ones also have to match.
    pub fn search(mut self, search: impl Into<String>) -> Self {
        self.add_search(search);
        self
    }

    /// Like [`Query::search`], for a query that is already in a variable.
    pub fn add_search(&mut self, search: impl Into<String>) {
        let search = search.into();
        self.search = Some(match self.search.take() {
            None => search,
            // Joining an invalid search with another one could make it valid, so
            // keep it as it is
            Some(current) if Search::parse(&current).is_err() => current,
            Some(_) if Search::parse(&search).is_err() => search,
            Some(current) => format!("{current} {search}"),
        });
    }

    pub fn sort(mut self, path: impl Into<String>, direction: Direction) -> Self {
        self.sort.push(SortKey {
            path: path.into(),
            direction,
        });
        self
    }

    pub fn limit_by(
        mut self,
        fields: impl IntoIterator<Item = impl Into<String>>,
        limit: usize,
    ) -> Self {
        self.limit_by = Some(LimitBy {
            fields: fields.into_iter().map(Into::into).collect(),
            limit,
        });
        self
    }

    pub fn limit_fields(&self) -> &[String] {
        self.limit_by.as_ref().map_or(&[], |l| &l.fields)
    }

    pub fn selection(&self) -> impl Iterator<Item = &str> {
        self.select.iter().map(|p| split_alias(p).1)
    }

    pub fn is_summary(&self) -> bool {
        !self.group_by.is_empty() || !self.aggregates.is_empty()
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

#[cfg(test)]
mod tests {
    use super::Query;

    #[test]
    fn adding_a_search_keeps_the_earlier_one() {
        let add = |searches: &[&str]| {
            let mut query = Query::default();
            searches.iter().for_each(|search| query.add_search(*search));
            query.search.unwrap()
        };
        assert_eq!(add(&["door", "\"a b\"", "code"]), "door \"a b\" code");
        // Joining any of these would hide the error
        assert_eq!(add(&["", "door"]), "");
        assert_eq!(add(&["door", " ", "code"]), " ");
        assert_eq!(add(&["\"door", "code\""]), "\"door");
    }
}
