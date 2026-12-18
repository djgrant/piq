//! Frontmatter location and parsing.
//!
//! The grammar is the YAML subset defined by the conformance cases, not full
//! YAML.

use crate::value::{is_js_space, js_number, js_trim, Value};
use memchr::{memchr, memmem};

#[derive(Debug, PartialEq)]
pub enum Fence {
    /// The frontmatter text spans `start..end`, and the body follows at `body`
    Closed { start: usize, end: usize, body: usize },
    /// The closing fence is not in the bytes read so far
    Open,
    Missing,
    /// `---` is followed by other text on the opening line
    Malformed,
}

/// Finds the frontmatter block in the first bytes of a file.
///
/// `searched` is how many bytes an earlier call already covered, so that
/// growing the buffer does not repeat the search.
pub fn find_fence(bytes: &[u8], searched: usize) -> Fence {
    let bom = if bytes.starts_with(b"\xef\xbb\xbf") { 3 } else { 0 };
    let head = &bytes[bom..];
    if !head.starts_with(b"---") {
        return Fence::Missing;
    }
    let start = bom
        + if head[3..].starts_with(b"\n") {
            4
        } else if head[3..].starts_with(b"\r\n") {
            5
        } else if head.len() < 5 {
            return Fence::Open;
        } else {
            return Fence::Malformed;
        };
    // Starting on the opening line's newline also finds an empty block
    let from = (start - 1).max(searched.saturating_sub(3));
    let Some(at) = memmem::find(&bytes[from..], b"\n---") else {
        return Fence::Open;
    };
    let newline = from + at;
    let end = if newline < start {
        start
    } else if newline > start && bytes[newline - 1] == b'\r' {
        newline - 1
    } else {
        newline
    };
    Fence::Closed { start, end, body: newline + 4 }
}

/// Splits `key: value`, returning the trimmed value.
fn split_key(line: &str) -> Option<(&str, &str)> {
    let bytes = line.as_bytes();
    if !matches!(bytes.first()?, b'a'..=b'z' | b'A'..=b'Z' | b'_') {
        return None;
    }
    let key_len = bytes
        .iter()
        .position(|b| !matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-'))?;
    let value = line[key_len..].trim_start_matches(is_js_space).strip_prefix(':')?;
    let value = value.trim_start_matches(is_js_space);
    if has_line_terminator(value) {
        return None;
    }
    Some((&line[..key_len], js_trim(value)))
}

fn split_item(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches(is_js_space);
    if rest.len() == line.len() {
        return None;
    }
    let rest = rest.strip_prefix('-')?;
    let item = rest.trim_start_matches(is_js_space);
    if item.len() == rest.len() || has_line_terminator(item) {
        return None;
    }
    Some(js_trim(item))
}

/// Reports characters that `.` does not match in a JavaScript regex. A lone
/// carriage return can be here because only `\n` and `\r\n` split lines.
fn has_line_terminator(s: &str) -> bool {
    memchr(b'\r', s.as_bytes()).is_some()
        || (!s.is_ascii() && s.contains(['\u{2028}', '\u{2029}']))
}

fn parse_value(s: &str) -> Value {
    let bytes = s.as_bytes();
    match bytes.first() {
        None => return Value::String(String::new()),
        Some(quote @ (b'"' | b'\'')) if bytes.last() == Some(quote) => {
            return Value::String(s.get(1..s.len() - 1).unwrap_or_default().to_owned());
        }
        Some(b'[') if bytes.last() == Some(&b']') => {
            let inner = &s[1..s.len() - 1];
            if js_trim(inner).is_empty() {
                return Value::Array(vec![]);
            }
            return Value::Array(inner.split(',').map(|v| parse_value(js_trim(v))).collect());
        }
        _ => {}
    }
    match s {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        "null" | "~" => Value::Null,
        _ => js_number(s).map_or_else(|| Value::String(s.to_owned()), Value::Number),
    }
}

enum Pending<'a> {
    Inline(&'a str),
    /// A key with no inline value. Its value may be block text or a list
    Block { lines: Vec<String>, indent: usize },
    List(Vec<Value>),
}

/// Parses the requested keys, storing each value at its key's index in `out`.
///
/// `accept` is called with each value as it is found. Parsing stops and
/// returns `false` as soon as it rejects one.
pub fn parse_keys(
    yaml: &str,
    keys: &[String],
    out: &mut Vec<Option<Value>>,
    accept: impl Fn(usize, &Value) -> bool,
) -> bool {
    out.clear();
    out.resize(keys.len(), None);
    let mut remaining = keys.len();
    // The key being read. The index is `None` when the key was not requested
    let mut current: Option<(Option<usize>, Pending)> = None;

    let mut commit = |current: &mut Option<(Option<usize>, Pending)>, remaining: &mut usize| {
        let Some((Some(index), pending)) = current.take() else {
            return true;
        };
        *remaining -= 1;
        let value = match pending {
            Pending::Inline(s) => parse_value(s),
            Pending::List(items) => Value::Array(items),
            Pending::Block { lines, .. } => match lines.as_slice() {
                [] => return true,
                [line] => parse_value(line),
                lines => Value::String(lines.join("\n")),
            },
        };
        let accepted = accept(index, &value);
        out[index] = Some(value);
        accepted
    };

    let mut seen = vec![false; keys.len()];
    let mut rest = Some(yaml);
    while let Some(text) = rest {
        let line = match memchr(b'\n', text.as_bytes()) {
            Some(at) => {
                rest = Some(&text[at + 1..]);
                text[..at].strip_suffix('\r').unwrap_or(&text[..at])
            }
            None => {
                rest = None;
                text
            }
        };

        if let Some((index, pending)) = &mut current {
            if let Pending::List(items) = pending {
                if let Some(item) = split_item(line) {
                    if index.is_some() {
                        items.push(parse_value(item));
                    }
                    continue;
                }
            }
            if let Pending::Block { lines, indent } = pending {
                if lines.is_empty() {
                    if let Some(item) = split_item(line) {
                        let first = index.map(|_| parse_value(item));
                        *pending = Pending::List(first.into_iter().collect());
                        continue;
                    }
                }
                let trimmed = line.trim_start_matches(is_js_space);
                if trimmed.is_empty() {
                    lines.push(String::new());
                    continue;
                }
                let line_indent = line[..line.len() - trimmed.len()].chars().count();
                if line_indent > 0 {
                    if *indent == 0 {
                        *indent = line_indent;
                    }
                    lines.push(line.chars().skip(*indent).collect());
                    continue;
                }
                // A line without indent ends the block. It is also a key line,
                // or is ignored
                if !commit(&mut current, &mut remaining) {
                    return false;
                }
                if remaining == 0 {
                    return true;
                }
            }
        }

        let Some((key, value)) = split_key(line) else {
            continue;
        };
        if !commit(&mut current, &mut remaining) {
            return false;
        }
        if remaining == 0 {
            return true;
        }
        let index = keys.iter().position(|k| k == key).filter(|&i| !seen[i]);
        if let Some(i) = index {
            seen[i] = true;
        }
        let pending = match value {
            "" | "|" | ">" => Pending::Block { lines: vec![], indent: 0 },
            value => Pending::Inline(value),
        };
        current = Some((index, pending));
    }
    commit(&mut current, &mut remaining)
}
