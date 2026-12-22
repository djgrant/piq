use crate::value::{write_json_field, write_json_key, write_json_list};
use crate::Value;
use serde::Deserialize;
use serde_json::Value as Json;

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
    alias: Option<String>,
    flat: bool,
}

/// How to name the values in a row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Keys {
    /// The full path, such as `params.slug`
    #[default]
    Path,
    /// The last segment, such as `slug`. When two paths end in the same name,
    /// the later value replaces the earlier one
    Name,
}

/// A named value in a row. The value is `None` when the document lacks it.
pub type Entry<'a> = (String, Option<&'a Value>);

impl Column {
    pub fn summary(name: &str) -> Self {
        Self {
            path: name.to_owned(),
            alias: None,
            flat: true,
            spread: false,
        }
    }
    pub fn new(path: &str) -> Self {
        let (alias, path) = crate::split_alias(path);
        Self {
            path: path.to_owned(),
            alias: alias.map(str::to_owned),
            flat: false,
            spread: path.ends_with(".*"),
        }
    }
}

impl Rows {
    /// Selects values from documents that something other than the engine
    /// read. Each document groups its values by namespace, such as
    /// `{"params": {"slug": "a"}}`.
    pub fn from_documents(select: &[String], documents: &[Json]) -> Self {
        let rows = documents.iter().map(|document| {
            let value = |path: &String| {
                let path = crate::split_alias(path).1;
                let (namespace, name) = path.split_once('.')?;
                let fields = document.get(namespace)?;
                Some(Value::from(
                    if name == "*" {
                        fields
                    } else {
                        fields.get(name)?
                    }
                    .clone(),
                ))
            };
            select.iter().map(value).collect()
        });
        Self {
            columns: select.iter().map(|p| Column::new(p)).collect(),
            rows: rows.collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Checks for name conflicts after expanding wildcards across all result rows.
    pub fn check_expanded_names(&self) -> Result<(), crate::Error> {
        if !self.columns.iter().any(|c| c.spread) {
            return Ok(());
        }
        let mut sources = std::collections::HashMap::new();
        let mut check = |name: String, source: String| {
            if let Some(previous) = sources.insert(name.clone(), source.clone()) {
                if previous != source {
                    return Err(crate::Error::new(format!(
                        "Duplicate output name '{name}' from '{previous}' and '{source}'"
                    )));
                }
            }
            Ok(())
        };
        for (i, column) in self.columns.iter().enumerate() {
            if let Some(namespace) = column.path.strip_suffix(".*") {
                for row in &self.rows {
                    if let Some(Value::Object(fields)) = &row[i] {
                        for (name, _) in fields {
                            check(name.clone(), format!("{namespace}.{name}"))?;
                        }
                    }
                }
            } else {
                let name = column
                    .alias
                    .as_deref()
                    .unwrap_or_else(|| column.path.rsplit('.').next().unwrap());
                check(name.to_owned(), column.path.clone())?;
            }
        }
        Ok(())
    }

    /// Returns the named values of each row, with wildcards expanded.
    pub fn entries(&self, keys: Keys) -> impl Iterator<Item = Vec<Entry<'_>>> {
        self.rows.iter().map(move |row| {
            let mut entries: Vec<Entry> = vec![];
            let mut add = |namespace: &str, name: &str, value| {
                let key = match keys {
                    Keys::Path if namespace.is_empty() => name.to_owned(),
                    Keys::Path => format!("{namespace}.{name}"),
                    Keys::Name => name.to_owned(),
                };
                match entries.iter_mut().find(|(k, _)| *k == key) {
                    Some(existing) => existing.1 = value,
                    None => entries.push((key, value)),
                }
            };
            for (column, value) in self.columns.iter().zip(row) {
                if let Some(alias) = &column.alias {
                    add("", alias, value.as_ref());
                    continue;
                }
                let (namespace, name) = column
                    .path
                    .rsplit_once('.')
                    .unwrap_or(("", column.path.as_str()));
                match value {
                    Some(Value::Object(fields)) if column.spread => fields
                        .iter()
                        .for_each(|(name, value)| add(namespace, name, Some(value))),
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

    /// Returns the rows as a JSON array, with the values of each row grouped by
    /// namespace. This is the form that [`Rows::from_documents`] reads.
    pub fn to_json_documents(&self) -> String {
        if self.columns.first().is_some_and(|c| c.flat) {
            return self.to_json(Keys::Name);
        }
        /// A column's index, its name within the namespace, and whether it
        /// is a wildcard
        type NamespaceField<'a> = (usize, &'a str, bool);
        let mut namespaces: Vec<(&str, Vec<NamespaceField>)> = vec![];
        for (i, column) in self.columns.iter().enumerate() {
            let (namespace, name) = column.path.split_once('.').unwrap_or((&column.path, ""));
            let field = (i, name, column.spread);
            match namespaces.iter_mut().find(|(n, _)| *n == namespace) {
                // A wildcard already includes the other fields
                Some((_, fields))
                    if fields
                        .iter()
                        .any(|(_, existing, spread)| *spread || *existing == name) => {}
                Some((_, fields)) if column.spread => *fields = vec![field],
                Some((_, fields)) => fields.push(field),
                None => namespaces.push((namespace, vec![field])),
            }
        }
        let mut out = String::new();
        write_json_list(&mut out, None, ['[', ']'], &self.rows, |row, out, _| {
            write_json_list(
                out,
                None,
                ['{', '}'],
                &namespaces,
                |(namespace, fields), out, _| {
                    write_json_key(namespace, out);
                    if let [(i, _, true)] = fields[..] {
                        row[i]
                            .as_ref()
                            .unwrap_or(&Value::Object(vec![]))
                            .write_json(out, None);
                        return;
                    }
                    let present = fields
                        .iter()
                        .filter_map(|(i, name, _)| Some((name, row[*i].as_ref()?)));
                    write_json_list(out, None, ['{', '}'], present, |(name, value), out, _| {
                        write_json_field(name, value, out, None)
                    });
                },
            );
        });
        out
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
        write_json_list(
            &mut out,
            indent,
            ['[', ']'],
            self.entries(keys),
            write_entries,
        );
        out
    }
}

fn write_entries(entries: Vec<Entry>, out: &mut String, indent: Option<usize>) {
    let present = entries
        .iter()
        .filter_map(|(key, value)| Some((key, (*value)?)));
    write_json_list(
        out,
        indent,
        ['{', '}'],
        present,
        |(key, value), out, indent| write_json_field(key, value, out, indent),
    );
}
