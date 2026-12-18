//! Frontmatter location and parsing.
//!
//! The grammar is the YAML subset defined by the conformance cases, not full
//! YAML.

use crate::value::{is_js_space, js_number, js_trim, Value};
use memchr::{memchr, memmem};

pub const NOT_CLOSED: &str = "opening frontmatter fence is not closed";
pub const MALFORMED: &str = "opening frontmatter fence must be followed by a newline";

#[derive(Debug, PartialEq)]
pub enum Fence {
    /// The frontmatter text spans `start..end`, and the body follows at `body`
    Closed {
        start: usize,
        end: usize,
        body: usize,
    },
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
    let bom = if bytes.starts_with(b"\xef\xbb\xbf") {
        3
    } else {
        0
    };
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
    Fence::Closed {
        start,
        end,
        body: newline + 4,
    }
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
    let value = line[key_len..]
        .trim_start_matches(is_js_space)
        .strip_prefix(':')?;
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
    memchr(b'\r', s.as_bytes()).is_some() || (!s.is_ascii() && s.contains(['\u{2028}', '\u{2029}']))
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

/// Receives keys as [`parse`] finds them.
pub trait Visitor {
    /// Returns where to store the key's value, or `None` to ignore the key.
    fn slot(&mut self, key: &str) -> Option<usize>;
    /// Takes a value, which is `None` when the key has none.
    fn store(&mut self, slot: usize, value: Option<Value>);
    /// Returns true once no more values are needed.
    fn done(&self) -> bool;
}

/// Collects every key, in document order. A repeated key keeps its first
/// value.
#[derive(Default)]
pub struct AllKeys(pub Vec<(String, Value)>);

impl Visitor for AllKeys {
    fn slot(&mut self, key: &str) -> Option<usize> {
        if self.0.iter().any(|(k, _)| k == key) {
            return None;
        }
        self.0.push((key.to_owned(), Value::Null));
        Some(self.0.len() - 1)
    }

    fn store(&mut self, slot: usize, value: Option<Value>) {
        match value {
            Some(value) => self.0[slot].1 = value,
            None => {
                self.0.remove(slot);
            }
        }
    }

    fn done(&self) -> bool {
        false
    }
}

enum Pending<'a> {
    Inline(&'a str),
    /// A key with no inline value. Its value may be block text or a list
    Block {
        lines: Vec<String>,
        indent: usize,
    },
    List(Vec<Value>),
}

impl Pending<'_> {
    fn into_value(self) -> Option<Value> {
        match self {
            Self::Inline(s) => Some(parse_value(s)),
            Self::List(items) => Some(Value::Array(items)),
            Self::Block { lines, .. } => match lines.as_slice() {
                [] => None,
                [line] => Some(parse_value(line)),
                lines => Some(Value::String(lines.join("\n"))),
            },
        }
    }

    /// Adds a line to the value. Returns false when the line is not part of
    /// it.
    fn push(&mut self, line: &str) -> bool {
        match self {
            Self::Inline(_) => false,
            Self::List(items) => {
                let item = split_item(line);
                items.extend(item.map(parse_value));
                item.is_some()
            }
            Self::Block { lines, indent } => {
                if let (true, Some(item)) = (lines.is_empty(), split_item(line)) {
                    *self = Self::List(vec![parse_value(item)]);
                    return true;
                }
                let text = line.trim_start_matches(is_js_space);
                if text.is_empty() {
                    lines.push(String::new());
                    return true;
                }
                let line_indent = line[..line.len() - text.len()].chars().count();
                if line_indent == 0 {
                    return false;
                }
                if *indent == 0 {
                    *indent = line_indent;
                }
                lines.push(line.chars().skip(*indent).collect());
                true
            }
        }
    }
}

/// Parses the text between the fences, stopping once the visitor is done.
pub fn parse(yaml: &str, visitor: &mut impl Visitor) {
    // The key being read. The slot is `None` for an ignored key, whose lines
    // must still be skipped
    let mut current: Option<(Option<usize>, Pending)> = None;

    for line in yaml.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some((_, pending)) = &mut current {
            if pending.push(line) {
                continue;
            }
        }
        let key = split_key(line);
        // Any other line without indent ends block text, but is ignored after
        // an inline value or a list
        if key.is_none() && !matches!(current, Some((_, Pending::Block { .. }))) {
            continue;
        }
        if let Some((Some(slot), pending)) = current.take() {
            visitor.store(slot, pending.into_value());
            if visitor.done() {
                return;
            }
        }
        current = key.map(|(key, value)| {
            let pending = match value {
                "" | "|" | ">" => Pending::Block {
                    lines: vec![],
                    indent: 0,
                },
                value => Pending::Inline(value),
            };
            (visitor.slot(key), pending)
        });
    }
    if let Some((Some(slot), pending)) = current {
        visitor.store(slot, pending.into_value());
    }
}
