use crate::value::{write_json_field, write_json_list};
use crate::Value;

/// Query results.
#[derive(Debug, Clone, PartialEq)]
pub struct Rows {
    pub(crate) columns: Vec<Column>,
    /// One value for each column, or `None` when the document lacks it
    pub(crate) rows: Vec<Vec<Option<Value>>>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Column {
    /// The path as selected, such as `params.slug` or `frontmatter.*`
    pub path: String,
    /// Set when the values are objects to be spread into the row
    pub spread: bool,
}

/// How to name the values in a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keys {
    /// The full path, such as `params.slug`
    Path,
    /// The last segment, such as `slug`. When two paths end in the same name,
    /// the later value replaces the earlier one
    Name,
}

/// A named value in a row. The value is `None` when the document lacks it.
pub type Entry<'a> = (String, Option<&'a Value>);

impl Rows {
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Returns the named values of each row, with wildcards expanded.
    pub fn entries(&self, keys: Keys) -> impl Iterator<Item = Vec<Entry<'_>>> {
        self.rows.iter().map(move |row| {
            let mut entries: Vec<Entry> = vec![];
            let mut add = |namespace: &str, name: &str, value| {
                let key = match keys {
                    Keys::Path => format!("{namespace}.{name}"),
                    Keys::Name => name.to_owned(),
                };
                match entries.iter_mut().find(|(k, _)| *k == key) {
                    Some(existing) => existing.1 = value,
                    None => entries.push((key, value)),
                }
            };
            for (column, value) in self.columns.iter().zip(row) {
                let (namespace, name) =
                    column.path.rsplit_once('.').unwrap_or(("", column.path.as_str()));
                match value {
                    Some(Value::Object(fields)) if column.spread => {
                        fields.iter().for_each(|(name, value)| add(namespace, name, Some(value)))
                    }
                    value => add(namespace, name, value.as_ref()),
                }
            }
            entries
        })
    }

    /// Returns the rows as a JSON array of objects, without missing values.
    pub fn to_json(&self, keys: Keys) -> String {
        self.write_array(keys, None)
    }

    /// Like [`Rows::to_json`], with indentation.
    pub fn to_json_pretty(&self, keys: Keys) -> String {
        self.write_array(keys, Some(0))
    }

    /// Returns each row as a JSON object on its own line.
    pub fn to_json_lines(&self, keys: Keys) -> String {
        let mut out = String::new();
        for entries in self.entries(keys) {
            write_entries(entries, &mut out, None);
            out.push('\n');
        }
        out
    }

    fn write_array(&self, keys: Keys, indent: Option<usize>) -> String {
        let mut out = String::new();
        write_json_list(&mut out, indent, ['[', ']'], self.entries(keys), write_entries);
        out
    }
}

fn write_entries(entries: Vec<Entry>, out: &mut String, indent: Option<usize>) {
    let present = entries.iter().filter_map(|(key, value)| Some((key, (*value)?)));
    write_json_list(out, indent, ['{', '}'], present, |(key, value), out, indent| {
        write_json_field(key, value, out, indent)
    });
}
