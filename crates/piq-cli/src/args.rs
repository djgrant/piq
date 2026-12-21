use crate::output::Format;
use crate::unique::UniqueNames;
use crate::Result;
use lexopt::prelude::*;
use piq_core::{
    js_number, Aggregate, Bound, Conditions, Constraint, Direction, LimitBy, Query, Range, SortKey,
    Summary, Value,
};
use std::ffi::OsString;
use std::path::PathBuf;

pub struct Args {
    pub request: Request,
    pub config: Option<PathBuf>,
    pub use_cache: bool,
}

// Only one is ever created, so its size does not matter
#[allow(clippy::large_enum_variant)]
pub enum Request {
    Help,
    Version,
    Skill,
    /// Show what can be queried, in one collection or in all of them
    Describe {
        collection: Option<String>,
    },
    Query {
        collection: String,
        query: Query,
        format: Format,
    },
}

const OPERATORS: &str = "eq, ieq, contains, icontains, word, iword, in, iin, gt, gte, lt, lte, \
                         exists. Put not: in front to exclude what one matches";

impl Args {
    pub fn parse(args: &[OsString]) -> Result<Self> {
        let mut parser = lexopt::Parser::from_args(args);
        let mut query = Query::default();
        let mut positional: Option<String> = None;
        let mut select: Option<String> = None;
        let mut formats: Vec<(String, Format)> = vec![];
        let (mut config, mut use_cache) = (None, true);
        let (mut help, mut version, mut schema) = (false, false, false);

        while let Some(arg) = parser.next()? {
            match arg {
                Long("scan") => {
                    let text = parser.value()?.string()?;
                    query.add_scan(parse_conditions(&text, "scan", |value| {
                        Value::String(value.to_owned())
                    })?);
                }
                Long("filter") => {
                    let text = parser.value()?.string()?;
                    query.add_filter(parse_conditions(&text, "filter", parse_scalar)?);
                }
                Long("search") => query.add_search(parser.value()?.string()?),
                Long("select") => select = Some(parser.value()?.string()?),
                Long("sort") => query.sort.push(parse_sort(&parser.value()?.string()?)?),
                Long("unique-by") => {
                    return Err("--unique-by was removed. Use --limit-by path:1".into())
                }
                Long("limit-by") => {
                    if query.limit_by.is_some() {
                        return Err("Use --limit-by once with comma-separated fields".into());
                    }
                    let text = parser.value()?.string()?;
                    let (paths, n) = text
                        .rsplit_once(':')
                        .ok_or("--limit-by expects path[,path...]:n")?;
                    let limit = parse_count(n, "limit-by")?;
                    if limit == 0 {
                        return Err("--limit-by requires a positive integer".into());
                    }
                    query.limit_by = Some(LimitBy {
                        fields: parse_paths(paths, "limit-by")?,
                        limit,
                    });
                }
                Long("group-by") => query
                    .group_by
                    .extend(parse_paths(&parser.value()?.string()?, "group-by")?),
                Long("count") => query.aggregates.push(Aggregate::Count),
                Long("min") => query
                    .aggregates
                    .push(Aggregate::Min(parser.value()?.string()?)),
                Long("max") => query
                    .aggregates
                    .push(Aggregate::Max(parser.value()?.string()?)),
                Long("sum") => query
                    .aggregates
                    .push(Aggregate::Sum(parser.value()?.string()?)),
                Long("avg") => query
                    .aggregates
                    .push(Aggregate::Avg(parser.value()?.string()?)),
                Long("having") => {
                    query
                        .having
                        .get_or_insert_with(Conditions::default)
                        .add(parse_conditions(
                            &parser.value()?.string()?,
                            "having",
                            parse_scalar,
                        )?)
                }
                Long("offset") => {
                    query.offset = Some(parse_count(&parser.value()?.string()?, "offset")?)
                }
                Long("limit") => {
                    query.limit = Some(parse_count(&parser.value()?.string()?, "limit")?)
                }
                Long("json") => formats.push(("--json".into(), Format::Json)),
                Long("table") => formats.push(("--table".into(), Format::Table)),
                Long("raw") => formats.push((
                    "--raw".into(),
                    Format::Raw {
                        flag: "--raw",
                        separator: '\n',
                    },
                )),
                Long("raw0") => formats.push((
                    "--raw0".into(),
                    Format::Raw {
                        flag: "--raw0",
                        separator: '\0',
                    },
                )),
                Long("schema") => schema = true,
                Long("config") => config = Some(PathBuf::from(parser.value()?)),
                Long("no-cache") => use_cache = false,
                Long("help") | Short('h') => help = true,
                Long("version") | Short('V') => version = true,
                Value(text) if positional.is_none() => positional = Some(text.string()?),
                _ => return Err(arg.unexpected().into()),
            }
        }

        let with = |request| {
            Ok(Self {
                request,
                config: config.clone(),
                use_cache,
            })
        };
        if help {
            return with(Request::Help);
        }
        if version {
            return with(Request::Version);
        }
        let collection = match positional {
            Some(name) if name == "skill" => return with(Request::Skill),
            Some(name) if !schema => name,
            collection => return with(Request::Describe { collection }),
        };
        if formats.len() > 1 {
            let flags: Vec<&str> = formats.iter().map(|(flag, _)| flag.as_str()).collect();
            return Err(format!(
                "Output modes are mutually exclusive, got: {}",
                flags.join(", ")
            )
            .into());
        }
        if let Some(select) = select {
            query.select = parse_paths(&select, "select")?;
            let mut names = std::collections::HashSet::new();
            for p in &query.select {
                let name = p
                    .split_once('=')
                    .map_or_else(|| p.rsplit('.').next().unwrap(), |(a, _)| a);
                if name.is_empty()
                    || name.contains('.')
                    || (p.contains('=') && p.ends_with(".*"))
                    || (name != "*" && !names.insert(name))
                {
                    return Err(format!("Duplicate or invalid output name '{name}'").into());
                }
            }
        } else if !query.is_summary() {
            return Err(format!(
                "--select is required. Run 'piq {collection} --schema' to see selectable paths."
            )
            .into());
        }
        let summary = Summary::new(&query, false)?;
        let width = summary.map_or(query.select.len(), |s| s.names.len());
        if query.limit_by.is_some() && query.sort.is_empty() {
            return Err("--limit-by requires ordering. Add a --sort".into());
        }
        let format = formats
            .pop()
            .map_or(Format::JsonLines, |(_, format)| format);
        if let Format::Raw { flag, .. } = format {
            if width != 1 {
                return Err(format!(
                    "{flag} expects exactly one --select path, got {}. Raw output has no field \
                     names to tell values apart.",
                    width
                )
                .into());
            }
        }
        with(Request::Query {
            collection,
            query,
            format,
        })
    }
}

/// Parses a JSON object, or `field[:not][:op]=value` as in [`parse_constraint`].
fn parse_conditions(
    input: &str,
    flag: &str,
    parse_value: impl Fn(&str) -> Value,
) -> Result<Conditions> {
    if input.trim_start().starts_with('{') {
        return serde_json::from_str(input)
            .and_then(|UniqueNames| serde_json::from_str(input))
            .map_err(|e| format!("--{flag} {input} is not valid: {e}").into());
    }
    let (field, constraint) = parse_constraint(input, flag, parse_value)?;
    Ok(Conditions::field(field, constraint))
}

/// Parses `field[:not][:op]=value`. `parse_value` converts the text of values
/// that must be equal, which are those of `eq`, `ieq`, `in` and `iin`.
fn parse_constraint(
    input: &str,
    flag: &str,
    parse_value: impl Fn(&str) -> Value,
) -> Result<(String, Constraint)> {
    let malformed = || format!("--{flag} expects field[:op]=value or a JSON object, got: {input}");
    let (left, text) = input.split_once('=').ok_or_else(malformed)?;
    if let Some(field) = left.strip_suffix('~') {
        return Err(format!(
            "--{flag} {input} is no longer supported. Use --{flag} {field}:contains={text}"
        )
        .into());
    }
    let (field, operator) = left.split_once(':').unwrap_or((left, "eq"));
    if field.is_empty() {
        return Err(malformed().into());
    }
    let (negated, operator) = match operator.strip_prefix("not") {
        Some("") => (true, "eq"),
        Some(rest) if rest.starts_with(':') => (true, &rest[1..]),
        _ => (false, operator),
    };
    // An empty value usually comes from an unset shell variable. All text sorts
    // after an empty lower bound, so the query would return almost everything
    if text.is_empty() && matches!(operator, "gt" | "gte" | "lt" | "lte" | "in" | "iin") {
        return Err(format!("--{flag} {input} needs a value after the =").into());
    }
    let bound = |inclusive| {
        Some(Bound {
            value: parse_decimal(text).unwrap_or_else(|| Value::String(text.to_owned())),
            inclusive,
        })
    };
    let lower = |inclusive| {
        Constraint::Range(Range {
            lower: bound(inclusive),
            upper: None,
        })
    };
    let upper = |inclusive| {
        Constraint::Range(Range {
            lower: None,
            upper: bound(inclusive),
        })
    };
    let constraint = match operator {
        "eq" | "ieq" => Constraint::Equals {
            value: parse_value(text),
            ignore_case: operator == "ieq",
        },
        "contains" | "icontains" => Constraint::Contains {
            text: text.to_owned(),
            ignore_case: operator == "icontains",
        },
        "word" | "iword" => Constraint::Word {
            text: text.to_owned(),
            ignore_case: operator == "iword",
        },
        "in" | "iin" => Constraint::In {
            values: parse_list(text, parse_value)
                .map_err(|e| format!("--{flag} {input} is not a valid JSON list: {e}"))?,
            ignore_case: operator == "iin",
        },
        "gt" => lower(false),
        "gte" => lower(true),
        "lt" => upper(false),
        "lte" => upper(true),
        "exists" => Constraint::Exists(
            text.parse()
                .map_err(|_| format!("exists must be true or false in --{flag} {input}"))?,
        ),
        _ => {
            return Err(format!(
                "Unknown operator '{operator}' in --{flag} {input}. Use one of: {OPERATORS}"
            )
            .into())
        }
    };
    let constraint = match negated {
        true => Constraint::Not(Box::new(constraint)),
        false => constraint,
    };
    Ok((field.to_owned(), constraint))
}

/// Reads values separated by commas. Text that starts with `[` is a JSON list,
/// whose values can contain commas.
fn parse_list(
    text: &str,
    parse_value: impl Fn(&str) -> Value,
) -> std::result::Result<Vec<Value>, serde_json::Error> {
    if text.trim_start().starts_with('[') {
        let values: Vec<serde_json::Value> = serde_json::from_str(text)?;
        return Ok(values.into_iter().map(Value::from).collect());
    }
    Ok(text.split(',').map(|v| parse_value(v.trim())).collect())
}

/// Reads booleans, null and plain decimal numbers. Other text stays text.
fn parse_scalar(text: &str) -> Value {
    match text {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        "null" => Value::Null,
        _ => parse_decimal(text).unwrap_or_else(|| Value::String(text.to_owned())),
    }
}

/// Reads a plain decimal number, such as `-1.5`.
fn parse_decimal(text: &str) -> Option<Value> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let is_decimal = match unsigned.split_once('.') {
        Some((whole, fraction)) => digits(whole) && digits(fraction),
        None => digits(unsigned),
    };
    is_decimal
        .then(|| js_number(text))
        .flatten()
        .map(Value::Number)
}

fn parse_count(text: &str, flag: &str) -> Result<usize> {
    text.parse()
        .map_err(|_| format!("--{flag} must be a non-negative integer, got: {text}").into())
}

/// Parses paths separated by commas. An empty path usually comes from an unset
/// shell variable. Ignoring it would return rows that are not unique.
fn parse_paths(input: &str, flag: &str) -> Result<Vec<String>> {
    let paths: Vec<String> = input.split(',').map(|path| path.trim().into()).collect();
    match paths.iter().any(String::is_empty) {
        true => Err(format!("--{flag} expects one or more paths, got: '{input}'").into()),
        false => Ok(paths),
    }
}

fn parse_sort(input: &str) -> Result<SortKey> {
    let (path, direction) = input.split_once(':').unwrap_or((input, "asc"));
    let direction = match direction {
        "asc" => Direction::Asc,
        "desc" => Direction::Desc,
        _ => return Err(format!("--sort direction must be asc or desc, got: {input}").into()),
    };
    Ok(SortKey {
        path: path.to_owned(),
        direction,
    })
}

#[cfg(test)]
mod tests {
    use super::parse_scalar;
    use piq_core::Value;

    #[test]
    fn only_plain_literals_convert() {
        for (text, expected) in [
            ("true", Value::Bool(true)),
            ("false", Value::Bool(false)),
            ("null", Value::Null),
            ("-1.5", Value::Number(-1.5)),
        ] {
            assert_eq!(parse_scalar(text), expected);
        }
        for text in ["True", "", "-", "1.", ".5", "1e3", "0x10", "1.2.3"] {
            assert_eq!(parse_scalar(text), Value::String(text.to_owned()));
        }
    }
}
