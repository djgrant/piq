//! Descriptions of what can be queried.

use crate::paths::Paths;
use crate::Result;
use piq_config::Project;
use std::path::Path;

pub fn project(config: &Path, project: &Project) -> Result<String> {
    let mut out = format!("Collections in {}:\n\n", config.display());
    for (name, entry) in &project.manifest.collections {
        out += &collection(name, &Paths::of(entry)?);
    }
    Ok(out)
}

pub fn collection(name: &str, paths: &Paths) -> String {
    let mut out = format!("{name}\n");
    for (label, names) in [
        ("scan:", &paths.scan),
        ("filter:", &paths.filter),
        ("select:", &paths.select),
    ] {
        if let Some(names) = names.as_ref().filter(|names| !names.is_empty()) {
            out += &format!("  {label:<7} {}\n", names.join(", "));
        }
    }
    out
}
