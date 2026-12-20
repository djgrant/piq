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
    /// Paths of the unique fields, such as `params.package`. Only the first row for
    /// each combination of their values is returned, in the order of the sort. The
    /// query is invalid without a sort. A missing value is the same as null
    #[serde(rename = "uniqueBy", skip_serializing_if = "Vec::is_empty")]
    pub unique_by: Vec<String>,
    /// The number of rows to leave out from the start, after sorting
    pub offset: Option<usize>,
    /// The number of rows to return, after sorting and the offset
    pub limit: Option<usize>,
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

    /// Keeps only the first row for each value of a field, such as
    /// `params.package`. Later calls add fields, and the query then keeps the first
    /// row for each combination of their values. The query also needs a sort.
    pub fn unique_by(mut self, path: impl Into<String>) -> Self {
        self.unique_by.push(path.into());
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
