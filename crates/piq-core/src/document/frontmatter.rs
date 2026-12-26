//! Frontmatter location, and its top-level keys.

use super::yaml::{is_empty, is_explicit, is_item, parse_value, plain_key, split_key, Line};
use crate::Value;
use memchr::memmem;
use std::borrow::Cow;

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
/// `searched` is the size of the previous buffer. A fence can end at the
/// end of the buffer only when the caller has reached the end of the file.
pub fn find_fence(bytes: &[u8], searched: usize, eof: bool) -> Fence {
    // A short read can split the BOM or the opening dashes.
    if !eof && bytes.len() < 6 {
        return Fence::Open;
    }
    let bom = if bytes.starts_with(b"\xef\xbb\xbf") {
        3
    } else {
        0
    };
    let head = &bytes[bom..];
    if !head.starts_with(b"---") {
        return Fence::Missing;
    }
    // Editors can leave invisible space after the fence
    let space = head[3..]
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    let start = match &head[3 + space..] {
        [b'\n', ..] => bom + space + 4,
        [b'\r', b'\n', ..] => bom + space + 5,
        [] | [b'\r'] => return Fence::Open,
        _ => return Fence::Malformed,
    };
    // Recheck the last line in case the read ended in the dashes or their
    // trailing spaces. The opening newline also starts an empty block's fence.
    let last = memchr::memrchr(b'\n', &bytes[..searched]).unwrap_or(0);
    let from = (start - 1).max(last);
    for at in memmem::find_iter(&bytes[from..], b"\n---") {
        let newline = from + at;
        let mut body = newline + 4;
        while matches!(bytes.get(body), Some(b' ' | b'\t')) {
            body += 1;
        }
        // A key such as `---draft` is still part of the YAML.
        match &bytes[body..] {
            [b'\n', ..] | [b'\r', b'\n', ..] => {}
            [] if eof => {}
            _ => continue,
        }
        let end = if newline < start {
            start
        } else if newline > start && bytes[newline - 1] == b'\r' {
            newline - 1
        } else {
            newline
        };
        return Fence::Closed { start, end, body };
    }
    Fence::Open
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

/// Splits a line without indent into a key and its value. Unlike YAML, this
/// accepts `key:value`.
fn split_top_key<'a>(line: &'a str, previous: &'a str) -> Option<(Cow<'a, str>, &'a str)> {
    let first = *line.as_bytes().first()?;
    if first.is_ascii_alphabetic() || first == b'_' {
        let is_name = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-');
        let length = line.bytes().take_while(|b| is_name(b)).count();
        let after = line[length..].trim_start_matches([' ', '\t']);
        if let Some(value) = after.strip_prefix(':') {
            let value = value.trim_start_matches([' ', '\t']);
            return Some((plain_key(Cow::Borrowed(&line[..length])), value));
        }
    }
    if matches!(first, b' ' | b'\t') || is_item(line) {
        return None;
    }
    split_key(line, previous)
}

/// A key being read. Keys that the visitor ignores have no pending value.
struct Pending<'a> {
    slot: usize,
    inline: &'a str,
    rest: Vec<Line<'a>>,
}

/// Reports whether a line belongs to the value above it.
fn continues(line: &str, inline: &str) -> bool {
    match line.as_bytes().first() {
        None | Some(b' ' | b'\t' | b'#') => true,
        Some(b'-') => is_empty(inline) && is_item(line),
        // Brackets are often not indented
        Some(b'[' | b'{') => is_empty(inline),
        Some(b']' | b'}') => is_empty(inline) || inline.starts_with(['[', '{']),
        _ => false,
    }
}

/// Parses the text between the fences, stopping once the visitor is done.
pub fn parse(yaml: &str, visitor: &mut impl Visitor) {
    let mut pending: Option<Pending> = None;
    let store = |pending: Option<Pending>, visitor: &mut dyn Visitor| {
        if let Some(Pending { slot, inline, rest }) = pending {
            visitor.store(slot, parse_value(inline, &rest, 0, 0));
        }
    };
    // All of the keys can have the same indent
    let mut base = None;
    let mut previous = "";
    for line in yaml.split('\n') {
        let mut line = line.strip_suffix('\r').unwrap_or(line);
        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        if base.is_none() && !is_empty(&line[indent..]) {
            base = Some(indent);
        }
        if is_explicit(previous) && line[indent..].starts_with(':') {
            line = &line[indent..];
        } else {
            line = &line[indent.min(base.unwrap_or(0))..];
        }
        if let Some(pending) = &mut pending {
            if continues(line, pending.inline) {
                pending.rest.push(Line::new(line));
                continue;
            }
        } else if matches!(line.as_bytes().first(), None | Some(b' ' | b'\t' | b'#')) {
            continue;
        }
        store(pending.take(), visitor);
        if visitor.done() {
            return;
        }
        pending = split_top_key(line, previous).and_then(|(key, inline)| {
            Some(Pending {
                slot: visitor.slot(&key)?,
                inline,
                rest: vec![],
            })
        });
        previous = line;
    }
    store(pending, visitor);
}

#[cfg(test)]
mod tests {
    use super::{find_fence, Fence};
    use crate::document::markdown::body_text;

    #[test]
    fn a_closing_fence_occupies_the_whole_line() {
        for newline in ["\n", "\r\n"] {
            for space in ["", " ", "\t", "  \t "] {
                for key in ["---title", "----", "---é"] {
                    let yaml = format!("{key}: yes{newline}id: 1");
                    let file = format!("---{space}{newline}{yaml}{newline}---{space}{newline}body");
                    let Fence::Closed { start, end, .. } = find_fence(file.as_bytes(), 0, true)
                    else {
                        panic!("missing fence in {file:?}");
                    };
                    assert_eq!(&file[start..end], yaml);
                    assert_eq!(body_text(file.as_bytes()), "body");
                }
            }
        }
    }

    #[test]
    fn a_block_is_found_wherever_the_reads_split_it() {
        let cases = [
            ("---\na: 1\n---\nbody", Some("a: 1")),
            ("---\r\na: 1\r\n---\r\nbody", Some("a: 1")),
            ("\u{feff}--- \t\na: 1\n---\n", Some("a: 1")),
            ("\u{feff}---  \r\na: 1\r\n---", Some("a: 1")),
            ("---\n---\nbody", Some("")),
            ("--- \r\n---\r\n", Some("")),
            ("---\n\n---\n", Some("")),
            ("---\n---draft: yes\n--- \t\nbody", Some("---draft: yes")),
            ("---\r\na: 1\r\n---   \t\r\nbody", Some("a: 1")),
            ("---\na: 1\n---  ", Some("a: 1")),
            ("---\n---draft: yes\n", None),
            ("---\na: 1\n--\n", None),
        ];
        for (text, expected) in cases {
            let whole = find_fence(text.as_bytes(), 0, true);
            let block = match whole {
                Fence::Closed { start, end, body } => {
                    assert!(
                        text[..body]
                            .trim_end_matches([' ', '\t'])
                            .ends_with("\n---"),
                        "{text:?}"
                    );
                    Some(&text[start..end])
                }
                _ => None,
            };
            assert_eq!(block, expected, "{text:?}");
            for split in 0..=text.len() {
                let first = find_fence(&text.as_bytes()[..split], 0, false);
                if first == Fence::Open {
                    let second = find_fence(text.as_bytes(), split, true);
                    assert_eq!(second, whole, "{text:?} read in two parts at {split}");
                } else {
                    assert_eq!(first, whole, "{text:?} cut at {split}");
                }
            }
        }
    }
}
