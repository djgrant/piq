//! Document values, with the conversions and ordering JavaScript gives them.

use std::cmp::Ordering;
use std::fmt::Write;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Value>),
}

/// Whitespace as matched by `\s` and `String.prototype.trim` in JavaScript.
/// Rust differs on U+FEFF and U+0085.
pub fn is_js_space(c: char) -> bool {
    c == '\u{feff}' || (c != '\u{85}' && c.is_whitespace())
}

pub fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_space)
}

/// Converts text the way `Number(text)` does. Returns `None` for NaN.
pub fn js_number(s: &str) -> Option<f64> {
    let first = *s.as_bytes().first()?;
    // Most values are words, so reject them before doing any real work
    if !matches!(first, b'0'..=b'9' | b'+' | b'-' | b'.' | b'I') {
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
                c.to_digit(radix).map(|d| n * f64::from(radix) + f64::from(d))
            });
        }
    }
    match s.trim_start_matches(['+', '-']) {
        "Infinity" if s.len() <= 9 => {
            return Some(if first == b'-' { f64::NEG_INFINITY } else { f64::INFINITY })
        }
        _ => {}
    }
    // Rust also parses "inf" and "nan", which JavaScript does not
    if !s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E')) {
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
    fn to_js_string(&self) -> String {
        match self {
            Value::Null => "null".into(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => js_number_to_string(*n),
            Value::String(s) => s.clone(),
            Value::Array(items) => items
                .iter()
                .map(|v| if *v == Value::Null { String::new() } else { v.to_js_string() })
                .collect::<Vec<_>>()
                .join(","),
        }
    }

    pub fn write_json(&self, out: &mut String) {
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
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_json(out);
                }
                out.push(']');
            }
        }
    }
}

pub fn write_json_string(s: &str, out: &mut String) {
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

/// Compares strings by UTF-16 code unit, as JavaScript does.
pub fn compare_str(a: &str, b: &str) -> Ordering {
    // Byte order only differs once a 4-byte character (a surrogate pair in
    // UTF-16) is involved
    let has_surrogates = |s: &str| s.bytes().any(|b| b >= 0xf0);
    if has_surrogates(a) || has_surrogates(b) {
        a.encode_utf16().cmp(b.encode_utf16())
    } else {
        a.cmp(b)
    }
}

/// Orders sort keys. Missing and null values come last in both directions.
pub fn compare(a: Option<&Value>, b: Option<&Value>, descending: bool) -> Ordering {
    let present = |v: Option<&Value>| !matches!(v, None | Some(Value::Null));
    match (present(a), present(b)) {
        (false, false) => return Ordering::Equal,
        (false, true) => return Ordering::Greater,
        (true, false) => return Ordering::Less,
        _ => {}
    }
    let order = match (a.unwrap(), b.unwrap()) {
        (Value::Number(a), Value::Number(b)) => a.partial_cmp(b).unwrap_or(Ordering::Equal),
        (Value::String(a), Value::String(b)) => compare_str(a, b),
        (a, b) => compare_str(&a.to_js_string(), &b.to_js_string()),
    };
    if descending {
        order.reverse()
    } else {
        order
    }
}
