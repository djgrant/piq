use crate::path_pattern::PathPattern;
use crate::{Error, Field};
use serde::{Deserialize, Serialize};

/// A set of markdown files and the values that can be read from them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Collection {
    /// The directory to search. A relative path starts at the project root.
    pub base: String,
    /// The pattern of file paths under `base`, such as `{year}/{slug}.md`
    pub path: String,
    /// Known frontmatter fields. `None` means that any field may exist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<Field>>,
    /// The body parts that queries may select
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub body: Vec<BodyPart>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BodyPart {
    Raw,
    Html,
    Headings,
}

impl BodyPart {
    pub const ALL: [Self; 3] = [Self::Raw, Self::Html, Self::Headings];

    pub fn name(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Html => "html",
            Self::Headings => "headings",
        }
    }
}

impl Collection {
    pub fn new(base: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            base: base.into(),
            path: path.into(),
            fields: None,
            body: vec![],
        }
    }

    /// Returns the names that `scan` accepts.
    pub fn params(&self) -> Result<Vec<String>, Error> {
        Ok(PathPattern::parse(&self.path)?.params)
    }

    /// Returns every path that can be selected. Includes `frontmatter.*` when
    /// the fields are not known.
    pub fn select_paths(&self) -> Result<Vec<String>, Error> {
        let mut paths: Vec<String> = self
            .params()?
            .iter()
            .map(|name| format!("params.{name}"))
            .collect();
        match &self.fields {
            Some(fields) => paths.extend(fields.iter().map(|f| format!("frontmatter.{}", f.name))),
            None => paths.push("frontmatter.*".into()),
        }
        paths.extend(self.body.iter().map(|part| format!("body.{}", part.name())));
        paths.push("file.path".into());
        Ok(paths)
    }
}
