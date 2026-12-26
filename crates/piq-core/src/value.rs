//! Document values, with the conversions and ordering JavaScript gives them.

use crate::Direction;
use num_bigint::BigUint;
use num_traits::ToPrimitive;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value as Json;
use std::cmp::Ordering;
use std::fmt::Write;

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

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Json::deserialize(deserializer).map(Self::from)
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
            // BigUint also accepts signs and underscores. Validate every digit,
            // even when the value is already too large for a finite number.
            let digits = s[2..].trim_start_matches('0');
            if digits.is_empty() {
                return Some(0.0);
            }
            if !digits.chars().all(|c| c.is_digit(radix)) {
                return None;
            }
            if digits.len() > f64::MAX_EXP as usize {
                return Some(f64::INFINITY);
            }
            // Rounding a prefix can turn a value just above halfway into a tie.
            return BigUint::parse_bytes(digits.as_bytes(), radix)?.to_f64();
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

impl Value {
    /// Formats the value the way `String(value)` does in JavaScript.
    pub fn to_js_string(&self) -> String {
        match self {
            Value::Null => "null".into(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => ryu_js::Buffer::new().format(*n).to_owned(),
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

    /// Writes text that is the same for two values only when they are equal. The
    /// order of an object's fields makes no difference.
    pub fn write_identity(&self, out: &mut String) {
        match self {
            // Negative zero equals zero, but has another JSON form
            Value::Number(n) if *n == 0.0 => out.push('0'),
            Value::Array(items) => write_json_list(out, None, ['[', ']'], items, |item, out, _| {
                item.write_identity(out)
            }),
            Value::Object(fields) => {
                let mut fields: Vec<_> = fields.iter().collect();
                fields.sort_by(|a, b| compare_str(&a.0, &b.0));
                write_json_list(out, None, ['{', '}'], fields, |(name, value), out, _| {
                    write_json_key(name, out);
                    value.write_identity(out);
                });
            }
            scalar => scalar.write_json(out, None),
        }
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
            Value::Number(n) => out.push_str(ryu_js::Buffer::new().format(*n)),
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
    use super::{compare_str, js_number, js_trim, Value};

    #[test]
    fn trims_javascript_whitespace() {
        assert_eq!(js_trim(" \u{feff}a b\u{a0}\n"), "a b");
        assert_eq!(js_trim("\u{85}a"), "\u{85}a");
        assert_eq!(js_trim(" \n"), "");
    }

    #[test]
    fn reads_decimal_and_prefixed_numbers() {
        for (text, expected) in [
            ("10", 10.0),
            ("+5", 5.0),
            (".5", 0.5),
            ("5.", 5.0),
            ("1e3", 1000.0),
            ("0x1F", 31.0),
            ("0b11", 3.0),
            ("0o17", 15.0),
            ("0X000", 0.0),
            ("0B0", 0.0),
            ("0O00", 0.0),
        ] {
            assert_eq!(js_number(text), Some(expected), "{text}");
        }
        for text in [
            "", "a", ".", "+", "1e", "1-2", "0x1g", "inf", "1 2", "0b2", "0b", "0o", "0x",
        ] {
            assert_eq!(js_number(text), None, "{text:?}");
        }
    }

    #[test]
    fn prefixed_integers_round_on_both_sides_of_a_tie() {
        for exponent in f64::MANTISSA_DIGITS..u64::BITS {
            let start = 1u64 << exponent;
            let half = 1u64 << (exponent - f64::MANTISSA_DIGITS);
            // The first tie rounds down to an even significand, the second up.
            for tie in [start + half, start + 3 * half] {
                for n in [tie - 1, tie, tie + 1] {
                    for text in [format!("{n:#b}"), format!("{n:#o}"), format!("{n:#x}")] {
                        assert_eq!(js_number(&text), Some(n as f64), "{text}");
                    }
                }
            }
        }
    }

    #[test]
    fn writes_numbers_as_javascript_does() {
        for (n, text) in [
            (0.1, "0.1"),
            (1e21, "1e+21"),
            (123_456_789_012_345_680_000.0, "123456789012345680000"),
            (1.5e-7, "1.5e-7"),
            (1e-6, "0.000001"),
            (0.00001234, "0.00001234"),
            (100.0, "100"),
            (f64::from_bits(1), "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
            (-1.25, "-1.25"),
            (1_234_567.875, "1234567.875"),
            (9_007_199_254_740_993_u64 as f64, "9007199254740992"),
            (1e20, "100000000000000000000"),
        ] {
            assert_eq!(Value::Number(n).to_js_string(), text);
            assert_eq!(Value::Number(n).to_json(), text);
        }
    }

    #[test]
    fn overflowing_integers_still_need_valid_digits() {
        let zeros = "0".repeat(1024);
        assert_eq!(js_number(&format!("0b1{zeros}")), Some(f64::INFINITY));
        assert_eq!(js_number(&format!("0b1{zeros}2")), None);
        assert_eq!(js_number(&format!("0x{zeros}f")), Some(15.0));
    }

    #[test]
    fn equally_short_decimals_use_the_even_last_digit() {
        let step = 2_f64.powi(-17);
        for (n, text) in [
            (1.0 + step, "1.0000076293945312"),
            (1.0 + 3.0 * step, "1.0000228881835938"),
            (-2_f64.powi(50) - 0.25, "-1125899906842624.2"),
        ] {
            assert_eq!(Value::Number(n).to_js_string(), text);
            assert_eq!(Value::Number(n).to_json(), text);
        }
    }

    #[test]
    fn json_keeps_every_value() {
        let json = |value: Value| value.to_json();
        assert_eq!(json(Value::Number(-0.0)), "-0");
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
