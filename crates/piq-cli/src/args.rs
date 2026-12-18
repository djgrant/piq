use crate::output::Format;
use crate::Result;
use lexopt::prelude::*;
use piq_core::{js_number, Constraint, Direction, Query, SortKey, Value};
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

const OPERATORS: [&str; 4] = ["eq", "ieq", "contains", "icontains"];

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
                    let (field, constraint) =
                        parse_constraint(&parser.value()?.string()?, "scan", |text| {
                            Value::String(text.to_owned())
                        })?;
                    query.scan.insert(field, constraint);
                }
                Long("filter") => {
                    let (field, constraint) =
                        parse_constraint(&parser.value()?.string()?, "filter", parse_scalar)?;
                    query.filter.insert(field, constraint);
                }
                Long("select") => select = Some(parser.value()?.string()?),
                Long("sort") => query.sort.push(parse_sort(&parser.value()?.string()?)?),
                Long("limit") => {
                    let text = parser.value()?.string()?;
                    query.limit = Some(text.parse().map_err(|_| {
                        format!("--limit must be a non-negative integer, got: {text}")
                    })?);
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
        let select = select.ok_or_else(|| {
            format!(
                "--select is required. Run 'piq {collection} --schema' to see selectable paths."
            )
        })?;
        query.select = select
            .split(',')
            .map(str::trim)
            .filter(|path| !path.is_empty())
            .map(str::to_owned)
            .collect();
        let format = formats
            .pop()
            .map_or(Format::JsonLines, |(_, format)| format);
        if let Format::Raw { flag, .. } = format {
            if query.select.len() != 1 {
                return Err(format!(
                    "{flag} expects exactly one --select path, got {}. Raw output has no field \
                     names to tell values apart.",
                    query.select.len()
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

/// Parses `field[:op]=value`.
fn parse_constraint(
    input: &str,
    flag: &str,
    parse_value: impl Fn(&str) -> Value,
) -> Result<(String, Constraint)> {
    let malformed = || format!("--{flag} expects field[:op]=value, got: {input}");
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
    let ignore_case = operator.starts_with('i');
    let constraint = match operator {
        "eq" | "ieq" => Constraint::Equals {
            value: parse_value(text),
            ignore_case,
        },
        "contains" | "icontains" => Constraint::Contains {
            text: text.to_owned(),
            ignore_case,
        },
        _ => {
            return Err(format!(
                "Unknown operator '{operator}' in --{flag} {input}. Use one of: {}",
                OPERATORS.join(", ")
            )
            .into())
        }
    };
    Ok((field.to_owned(), constraint))
}

/// Reads booleans, null and plain decimal numbers. Other text stays text.
fn parse_scalar(text: &str) -> Value {
    let is_decimal = || {
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let unsigned = text.strip_prefix('-').unwrap_or(text);
        match unsigned.split_once('.') {
            Some((whole, fraction)) => digits(whole) && digits(fraction),
            None => digits(unsigned),
        }
    };
    match text {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        "null" => Value::Null,
        _ if is_decimal() => js_number(text).map_or(Value::Null, Value::Number),
        _ => Value::String(text.to_owned()),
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
