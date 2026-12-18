use crate::Result;
use piq_core::{Keys, Rows, Value};

#[derive(Debug, Clone, Copy)]
pub enum Format {
    JsonLines,
    Json,
    Table,
    /// Bare values, each followed by a separator
    Raw {
        flag: &'static str,
        separator: char,
    },
}

pub fn render(rows: &Rows, format: Format) -> Result<String> {
    match format {
        Format::JsonLines => Ok(rows.to_json_lines(Keys::Name)),
        Format::Json => Ok(rows.to_json_pretty(Keys::Name) + "\n"),
        Format::Table => Ok(table(rows)),
        Format::Raw { flag, separator } => raw(rows, flag, separator),
    }
}

fn table(rows: &Rows) -> String {
    if rows.is_empty() {
        return "(no results)\n".into();
    }
    let rows: Vec<_> = rows.entries(Keys::Name).collect();
    let mut columns: Vec<&str> = vec![];
    for (name, _) in rows.iter().flatten() {
        if !columns.contains(&name.as_str()) {
            columns.push(name);
        }
    }
    let cell = |value: Option<&Value>| match value {
        None => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(value) => value.to_json(),
    };
    let mut lines: Vec<Vec<String>> = vec![columns.iter().map(|c| c.to_string()).collect()];
    lines.extend(rows.iter().map(|row| {
        columns
            .iter()
            .map(|column| {
                cell(
                    row.iter()
                        .find(|(name, _)| name == column)
                        .and_then(|(_, v)| *v),
                )
            })
            .collect()
    }));
    let widths: Vec<usize> = (0..columns.len())
        .map(|i| {
            lines
                .iter()
                .map(|line| line[i].chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    lines.insert(1, widths.iter().map(|width| "-".repeat(*width)).collect());

    let mut out = String::new();
    for line in lines {
        let cells: Vec<String> = line
            .iter()
            .zip(&widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect();
        out += cells.join("  ").trim_end();
        out.push('\n');
    }
    out
}

fn raw(rows: &Rows, flag: &str, separator: char) -> Result<String> {
    let mut out = String::new();
    for row in rows.entries(Keys::Name) {
        let [(_, value)] = row.as_slice() else {
            return Err(format!(
                "{flag} expects one value per row, got {}. Select a single concrete path, not a \
                 wildcard.",
                row.len()
            )
            .into());
        };
        match value {
            None | Some(Value::Null) => {}
            Some(value @ (Value::Array(_) | Value::Object(_))) => {
                let kind = if matches!(value, Value::Array(_)) {
                    "an array"
                } else {
                    "an object"
                };
                return Err(format!(
                    "{flag} expects a string, number, or boolean, got {kind}. Use --json for \
                     structured values."
                )
                .into());
            }
            Some(value) => out += &value.to_js_string(),
        }
        out.push(separator);
    }
    Ok(out)
}
