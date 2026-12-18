//! Descriptions of what can be queried.

use crate::paths::Paths;
use crate::Result;
use piq_config::Project;
use piq_core::Field;
use std::path::Path;

/// Lists every collection, without the details of its fields.
pub fn project(config: &Path, project: &Project) -> Result<String> {
    let mut out = format!("Collections in {}:\n\n", config.display());
    for (name, entry) in &project.manifest.collections {
        out += &names(name, &Paths::of(entry)?);
    }
    Ok(out)
}

/// Describes a collection, with a line for each field if there are details.
pub fn collection(name: &str, paths: &Paths) -> String {
    let mut out = names(name, paths);
    let fields = paths.filter.as_deref().unwrap_or_default();
    if !fields.iter().any(Field::has_details) {
        return out;
    }
    out += "\nfields:\n";
    let rows: Vec<(&Field, String)> = fields.iter().map(|f| (f, field_type(f))).collect();
    let name_width = width(rows.iter().map(|(field, _)| field.name.as_str()));
    let type_width = width(rows.iter().map(|(_, kind)| kind.as_str()));
    for (
        Field {
            name, description, ..
        },
        kind,
    ) in &rows
    {
        // A description can have several lines
        let description = description.as_deref().unwrap_or_default();
        let description = description.split_whitespace().collect::<Vec<_>>().join(" ");
        let line = format!("  {name:<name_width$}  {kind:<type_width$}  {description}");
        out += line.trim_end();
        out += "\n";
    }
    out
}

fn field_type(field: &Field) -> String {
    let kind = field.kind.map(|kind| kind.name());
    let optional = field.optional.then_some("optional");
    kind.into_iter()
        .chain(optional)
        .collect::<Vec<_>>()
        .join(", ")
}

fn width<'a>(column: impl Iterator<Item = &'a str>) -> usize {
    column.map(|text| text.chars().count()).max().unwrap_or(0)
}

fn names(name: &str, paths: &Paths) -> String {
    let mut out = format!("{name}\n");
    let filter = paths.filter.as_ref();
    let filter = filter.map(|fields| fields.iter().map(|f| f.name.clone()).collect());
    for (label, names) in [
        ("scan:", &paths.scan),
        ("filter:", &filter),
        ("select:", &paths.select),
    ] {
        if let Some(names) = names.as_ref().filter(|names| !names.is_empty()) {
            out += &format!("  {label:<7} {}\n", names.join(", "));
        }
    }
    out
}
