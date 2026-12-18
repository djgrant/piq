//! Descriptions of what can be queried.

use crate::Result;
use piq_config::{CollectionEntry, Project};
use piq_core::Collection;
use std::path::Path;

pub fn project(config: &Path, project: &Project) -> Result<String> {
    let mut out = format!("Collections in {}:\n\n", config.display());
    for (name, entry) in &project.manifest.collections {
        out += &match entry {
            CollectionEntry::Files(files) => collection(name, files)?,
            CollectionEntry::Host { host } => {
                format!("{name}\n  ({host}. Run 'piq {name} --schema' for its fields)\n")
            }
        };
    }
    Ok(out)
}

pub fn collection(name: &str, collection: &Collection) -> Result<String> {
    let mut out = format!("{name}\n");
    let mut line = |label: &str, names: &[String]| {
        if !names.is_empty() {
            out += &format!("  {label:<7} {}\n", names.join(", "));
        }
    };
    line("scan:", &collection.params()?);
    line("filter:", collection.fields.as_deref().unwrap_or_default());
    line("select:", &collection.select_paths()?);
    Ok(out)
}
