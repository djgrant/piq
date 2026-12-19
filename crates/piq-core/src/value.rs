//! Document values, with the conversions and ordering JavaScript gives them.

use crate::Direction;
use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::{Serialize, Serializer};
use serde_json::Value as Json;
use std::cmp::Ordering;
use std::fmt::{self, Write};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Value>),
    /// Fields in the order they were found
    Object(Vec<(String, Value)>),
}

impl From<Json> for Value {
    fn from(json: Json) -> Self {
        match json {
            Json::Null => Self::Null,
            Json::Bool(b) => Self::Bool(b),
            Json::Number(n) => Self::Number(n.as_f64().unwrap_or(f64::NAN)),
            Json::String(s) => Self::String(s),
            Json::Array(items) => Self::Array(items.into_iter().map(Self::from).collect()),
            Json::Object(fields) => Self::Object(
                fields
                    .into_iter()
                    .map(|(k, v)| (k, Self::from(v)))
                    .collect(),
            ),
        }
    }
}

impl Serialize for Value {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Null => serializer.serialize_unit(),
            Self::Bool(b) => serializer.serialize_bool(*b),
            Self::Number(n) => serializer.serialize_f64(*n),
            Self::String(s) => serializer.serialize_str(s),
            Self::Array(items) => serializer.collect_seq(items),
            Self::Object(fields) => serializer.collect_map(fields.iter().map(|(k, v)| (k, v))),
        }
    }
}

// Going through `Json` instead would make and drop a map for every object
impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ValueVisitor;

        impl<'de> Visitor<'de> for ValueVisitor {
            type Value = Value;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a value")
            }

            fn visit_unit<E>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }

            fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
                Ok(Value::Bool(value))
            }

            fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
                Ok(Value::Number(value as f64))
            }

            fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
                Ok(Value::Number(value as f64))
            }

            fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
                Ok(Value::Number(value))
            }

            fn visit_str<E>(self, value: &str) -> Result<Value, E> {
                Ok(Value::String(value.to_owned()))
            }

            fn visit_string<E>(self, value: String) -> Result<Value, E> {
                Ok(Value::String(value))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Value, A::Error> {
                let mut found = vec![];
                while let Some(item) = items.next_element()? {
                    found.push(item);
                }
                Ok(Value::Array(found))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<Value, A::Error> {
                let mut found = vec![];
                while let Some(field) = fields.next_entry()? {
                    found.push(field);
                }
                Ok(Value::Object(found))
            }
        }

        deserializer.deserialize_any(ValueVisitor)
    }
}

/// Whitespace as matched by `\s` and `String.prototype.trim` in JavaScript.
/// Rust differs on U+FEFF and U+0085.
pub fn is_js_space(c: char) -> bool {
    c == '\u{feff}' || (c != '\u{85}' && c.is_whitespace())
}

pub fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_space)
}

/// Converts text the way `Number(text)` does, apart from `Infinity`. Returns
/// `None` when it is not a number.
pub fn js_number(s: &str) -> Option<f64> {
    let first = *s.as_bytes().first()?;
    // Most values are words, so reject them before doing any real work
    if !matches!(first, b'0'..=b'9' | b'+' | b'-' | b'.') {
        return None;
    }
    if first == b'0' && s.len() > 2 {
        let radix = match s.as_bytes()[1] {
            b'x' | b'X' => 16,
            b'o' | b'O' => 8,
            b'b' | b'B' => 2,
            _ => 0,
        };
        if radix != 0 {
            return s[2..].chars().try_fold(0.0, |n, c| {
                c.to_digit(radix)
                    .map(|d| n * f64::from(radix) + f64::from(d))
            });
        }
    }
    // Rust also parses "inf" and "nan", which JavaScript does not
    if !s
        .bytes()
        .all(|b| matches!(b, b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E'))
    {
        return None;
    }
    s.parse().ok()
}

/// Formats a number the way `String(number)` does.
pub fn js_number_to_string(n: f64) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if n == 0.0 {
        return "0".into();
    }
    let abs = n.abs();
    if (1e-6..1e21).contains(&abs) {
        return format!("{n}");
    }
    let s = format!("{n:e}");
    match s.split_once('e') {
        Some((mantissa, exp)) if !exp.starts_with('-') => format!("{mantissa}e+{exp}"),
        _ => s,
    }
}

impl Value {
    /// Formats the value the way `String(value)` does in JavaScript.
    pub fn to_js_string(&self) -> String {
        match self {
            Value::Null => "null".into(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => js_number_to_string(*n),
            Value::String(s) => s.clone(),
            Value::Array(items) => items
                .iter()
                .map(|v| {
                    if *v == Value::Null {
                        String::new()
                    } else {
                        v.to_js_string()
                    }
                })
                .collect::<Vec<_>>()
                .join(","),
            Value::Object(_) => "[object Object]".into(),
        }
    }

    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out, None);
        out
    }

    /// Writes JSON. With `indent`, writes one item per line, starting from
    /// that many levels of indentation, like `JSON.stringify(value, null, 2)`.
    pub fn write_json(&self, out: &mut String, indent: Option<usize>) {
        match self {
            Value::Null => out.push_str("null"),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            // JSON has no infinity, but parsers overflow this to it
            Value::Number(n) if n.is_infinite() => {
                out.push_str(if *n > 0.0 { "1e999" } else { "-1e999" })
            }
            Value::Number(n) if *n == 0.0 && n.is_sign_negative() => out.push_str("-0"),
            Value::Number(n) => out.push_str(&js_number_to_string(*n)),
            Value::String(s) => write_json_string(s, out),
            Value::Array(items) => {
                write_json_list(out, indent, ['[', ']'], items, |item, out, indent| {
                    item.write_json(out, indent)
                })
            }
            Value::Object(fields) => write_json_list(
                out,
                indent,
                ['{', '}'],
                fields,
                |(key, value), out, indent| write_json_field(key, value, out, indent),
            ),
        }
    }
}

pub fn write_json_field(key: &str, value: &Value, out: &mut String, indent: Option<usize>) {
    write_json_string(key, out);
    out.push_str(if indent.is_some() { ": " } else { ":" });
    value.write_json(out, indent);
}

pub fn write_json_key(key: &str, out: &mut String) {
    write_json_string(key, out);
    out.push(':');
}

pub fn write_json_list<T>(
    out: &mut String,
    indent: Option<usize>,
    [open, close]: [char; 2],
    items: impl IntoIterator<Item = T>,
    mut write: impl FnMut(T, &mut String, Option<usize>),
) {
    let new_line = |out: &mut String, level: usize| {
        out.push('\n');
        out.extend(std::iter::repeat_n("  ", level));
    };
    let inner = indent.map(|level| level + 1);
    let mut empty = true;
    out.push(open);
    for item in items {
        if !std::mem::take(&mut empty) {
            out.push(',');
        }
        if let Some(level) = inner {
            new_line(out, level);
        }
        write(item, out, inner);
    }
    if let (Some(level), false) = (indent, empty) {
        new_line(out, level);
    }
    out.push(close);
}

fn write_json_string(s: &str, out: &mut String) {
    out.push('"');
    let mut start = 0;
    for (i, b) in s.bytes().enumerate() {
        if b >= 0x20 && b != b'"' && b != b'\\' {
            continue;
        }
        out.push_str(&s[start..i]);
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            _ => write!(out, "\\u{b:04x}").expect("writing to a String cannot fail"),
        }
        start = i + 1;
    }
    out.push_str(&s[start..]);
    out.push('"');
}

/// Orders strings by UTF-16 code unit, as JavaScript does.
pub fn compare_str(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let Some(at) = a.iter().zip(b).position(|(a, b)| a != b) else {
        return a.len().cmp(&b.len());
    };
    // UTF-8 bytes sort by code point. UTF-16 differs only in that characters
    // above U+FFFF, which start with F0 to F4, come before U+E000 to U+FFFF,
    // which start with EE or EF
    let order = |byte: u8| match byte {
        0xee | 0xef => byte + 0x10,
        _ => byte,
    };
    order(a[at]).cmp(&order(b[at]))
}

/// Orders two sort keys. Missing and null values come last in both directions.
///
/// Numbers come before all other values, which compare as text. Comparing a
/// number with a string as text would allow cycles, such as 9 < 10 < "5a" < 9,
/// and Rust's sort panics on those.
pub fn compare(a: Option<&Value>, b: Option<&Value>, direction: Direction) -> Ordering {
    let present = |v: &&Value| **v != Value::Null;
    compare_present(
        a.filter(present),
        b.filter(present),
        direction,
        |a, b| match (a, b) {
            (Value::Number(a), Value::Number(b)) => a.partial_cmp(b).unwrap_or(Ordering::Equal),
            (Value::Number(_), _) => Ordering::Less,
            (_, Value::Number(_)) => Ordering::Greater,
            (Value::String(a), Value::String(b)) => compare_str(a, b),
            (a, b) => compare_str(&a.to_js_string(), &b.to_js_string()),
        },
    )
}

/// Orders values that may be missing, with missing values last in both
/// directions.
pub fn compare_present<T>(
    a: Option<T>,
    b: Option<T>,
    direction: Direction,
    compare: impl Fn(T, T) -> Ordering,
) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(a), Some(b)) => match direction {
            Direction::Asc => compare(a, b),
            Direction::Desc => compare(a, b).reverse(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{compare_str, Value};

    #[test]
    fn json_keeps_every_value() {
        let json = |value: Value| value.to_json();
        assert_eq!(json(Value::Number(-0.0)), "-0");
        assert_eq!(json(Value::Number(1e21)), "1e+21");
        assert_eq!(json(Value::Number(1.5e-7)), "1.5e-7");
        // Parsers overflow these to infinity
        assert_eq!(json(Value::Number(f64::INFINITY)), "1e999");
        assert_eq!(json(Value::Number(f64::NEG_INFINITY)), "-1e999");
        let text = "\"\\\n\r\t\u{1}é🎉";
        assert_eq!(json(Value::String(text.into())), r#""\"\\\n\r\t\u0001é🎉""#);
    }

    #[test]
    fn compare_str_matches_utf16_order() {
        let strings = [
            "",
            "a",
            "ab",
            "b",
            "é",
            "è",
            "日",
            "\u{d7ff}",
            "\u{e000}",
            "\u{ff21}",
            "\u{ffff}",
            "\u{10000}",
            "🎉",
            "🎊",
            "\u{10ffff}",
            "a🎉",
            "a\u{e000}",
            "🎉a",
        ];
        for a in strings {
            for b in strings {
                let expected = a.encode_utf16().cmp(b.encode_utf16());
                assert_eq!(compare_str(a, b), expected, "{a:?} {b:?}");
            }
        }
    }
}
