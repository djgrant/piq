//! YAML values, as frontmatter uses them.
//!
//! Valid YAML gives the values of the YAML 1.2 core schema, apart from the
//! number forms that [`js_number`] adds. Anchors, aliases and tags are read as
//! text. Text that is not valid YAML is kept as a string, because people write
//! titles such as `@sveltejs/kit` or `{#if ...}` without quotes.

use crate::value::{js_number, Value};
use std::borrow::Cow;

/// How deeply lists and maps can nest. Deeper values are kept as text, so that
/// no document can use up the stack.
const MAX_DEPTH: usize = 64;

#[derive(Clone, Copy)]
pub struct Line<'a> {
    raw: &'a str,
    /// The column where the text starts
    indent: usize,
    /// Keeps space at the end, which a backslash can escape
    text: &'a str,
}

impl<'a> Line<'a> {
    pub fn new(raw: &'a str) -> Self {
        let text = raw.trim_start_matches(is_space);
        Self {
            raw,
            indent: raw.len() - text.len(),
            text,
        }
    }

    fn is_blank(&self) -> bool {
        self.text.is_empty()
    }

    fn is_skipped(&self) -> bool {
        self.is_blank() || self.text.starts_with('#')
    }

    fn is_item(&self) -> bool {
        is_item(self.text)
    }
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t')
}

pub fn is_item(text: &str) -> bool {
    text == "-" || text.starts_with("- ") || text.starts_with("-\t")
}

/// Parses the value of a key or list item. `inline` is the text on the same
/// line, and `rest` is the lines below that belong to it. `parent` is the
/// column of the key or item. Returns `None` when there is no value.
pub fn parse_value(inline: &str, rest: &[Line], parent: usize, depth: usize) -> Option<Value> {
    let inline = inline.trim_start_matches(is_space);
    match inline.as_bytes().first() {
        None | Some(b'#') => return parse_block(rest, parent, depth),
        Some(b'|' | b'>') => {
            if let Some(text) = parse_block_text(inline, rest, parent) {
                return Some(Value::String(text));
            }
        }
        Some(b'"' | b'\'' | b'[' | b'{') => {
            let mut source = Cow::Borrowed(inline);
            for line in rest {
                source.to_mut().push('\n');
                source.to_mut().push_str(line.raw);
            }
            let mut flow = Flow {
                source: &source,
                at: 0,
            };
            let value = flow.value(depth);
            if value.is_some() && flow.at_end() {
                return value;
            }
            // Not valid YAML, such as 'it's'
            let text = fold_plain(inline, rest);
            let quote = |q| text.strip_prefix(q)?.strip_suffix(q);
            let inner = quote('"').or_else(|| quote('\''));
            return Some(Value::String(inner.unwrap_or(&text).to_owned()));
        }
        _ => {}
    }
    Some(scalar(&fold_plain(inline, rest)))
}

/// Parses lines that start a list, a map or a scalar of their own.
fn parse_block(lines: &[Line], parent: usize, depth: usize) -> Option<Value> {
    let start = lines.iter().position(|line| !line.is_skipped())?;
    let lines = &lines[start..];
    let first = lines[0];
    if depth >= MAX_DEPTH {
        return Some(Value::String(fold_plain(first.text, &lines[1..]).into()));
    }
    if first.is_item() {
        return Some(parse_list(lines, depth));
    }
    if starts_map(first.text) {
        return Some(parse_map(lines, depth));
    }
    parse_value(first.text, &lines[1..], parent, depth + 1)
}

/// Returns how many of the lines are below `indent`, blank, comments or closing
/// brackets.
fn nested(lines: &[Line], indent: usize) -> usize {
    lines
        .iter()
        .position(|line| {
            !line.is_skipped() && line.indent <= indent && !line.text.starts_with([']', '}'])
        })
        .unwrap_or(lines.len())
}

fn parse_list(mut lines: &[Line], depth: usize) -> Value {
    let mut items = vec![];
    while let Some((line, below)) = lines.split_first() {
        if line.is_skipped() || !line.is_item() {
            lines = below;
            continue;
        }
        let (rest, next) = below.split_at(nested(below, line.indent));
        let text = line.text[1..].trim_start_matches(is_space);
        let value = if is_item(text) || starts_map(text) {
            // `- a: 1` and `- - 1` start a map or list on the item's line
            let mut inner = vec![Line {
                raw: text,
                indent: line.indent + line.text.len() - text.len(),
                text,
            }];
            inner.extend_from_slice(rest);
            parse_block(&inner, line.indent, depth + 1)
        } else {
            parse_value(text, rest, line.indent, depth + 1)
        };
        items.push(value.unwrap_or(Value::Null));
        lines = next;
    }
    Value::Array(items)
}

fn parse_map(mut lines: &[Line], depth: usize) -> Value {
    let mut fields: Vec<(String, Value)> = vec![];
    let mut previous = Line::new("");
    while let Some((line, below)) = lines.split_first() {
        if line.is_skipped() {
            lines = below;
            continue;
        }
        let above = std::mem::replace(&mut previous, *line);
        let Some((key, inline)) = split_key(line.text, above.text) else {
            lines = below;
            continue;
        };
        // An explicit key sets the indent even if the colon is farther right.
        let indent = if line.text.starts_with(':') && is_explicit(above.text) {
            above.indent
        } else {
            line.indent
        };
        let mut end = nested(below, indent);
        // A list can start in the same column as its key
        if is_empty(inline) {
            while below
                .get(end)
                .is_some_and(|l| l.indent == indent && l.is_item())
            {
                end += 1 + nested(&below[end + 1..], indent);
            }
        }
        let (rest, next) = below.split_at(end);
        if !fields.iter().any(|(k, _)| *k == key) {
            let value = parse_value(inline, rest, indent, depth + 1).unwrap_or(Value::Null);
            fields.push((key.into_owned(), value));
        }
        lines = next;
    }
    Value::Object(fields)
}

/// Reports whether the text after a key is blank or a comment, so that the
/// value is on the lines below.
pub fn is_empty(inline: &str) -> bool {
    inline.is_empty() || inline.starts_with('#')
}

pub fn is_explicit(text: &str) -> bool {
    text == "?" || text.starts_with("? ") || text.starts_with("?\t")
}

fn starts_map(text: &str) -> bool {
    is_explicit(text) || split_key(text, "").is_some()
}

/// Splits `key: value`. In an explicit pair the name is on the previous
/// non-comment line (`? key`) and this line starts with `:`.
pub fn split_key<'a>(text: &'a str, previous: &'a str) -> Option<(Cow<'a, str>, &'a str)> {
    let first = *text.as_bytes().first()?;
    let (key, end) = if first == b':' && is_explicit(previous) {
        let name = previous[1..].trim_start_matches(is_space);
        let key = if name.starts_with(['"', '\'']) {
            let mut flow = Flow {
                source: name,
                at: 0,
            };
            let quoted = flow.quoted()?;
            flow.at_end().then_some(Cow::Owned(quoted))?
        } else {
            plain_key(Cow::Borrowed(strip_comment(name)))
        };
        (key, 0)
    } else if matches!(first, b'"' | b'\'') {
        let mut flow = Flow {
            source: text,
            at: 0,
        };
        let key = flow.quoted()?;
        (Cow::Owned(key), flow.at)
    } else {
        if is_explicit(text) || b"[]{},#&*!|>%@`".contains(&first) {
            return None;
        }
        let colon = text
            .match_indices(':')
            .map(|(at, _)| at)
            .find(|at| text[at + 1..].is_empty() || text[at + 1..].starts_with(is_space))?;
        let key = text[..colon].trim_end_matches(is_space);
        if strip_comment(key).len() < key.len() {
            return None;
        }
        (plain_key(Cow::Borrowed(key)), colon)
    };
    let rest = text[end..].trim_start_matches(is_space).strip_prefix(':')?;
    if !(rest.is_empty() || rest.starts_with(is_space)) {
        return None;
    }
    Some((key, rest.trim_start_matches(is_space)))
}

/// Parses text after `|` or `>`, such as `>-`. Returns `None` when the line is
/// not a valid header.
fn parse_block_text(header: &str, rest: &[Line], parent: usize) -> Option<String> {
    let folds = header.starts_with('>');
    let header = strip_comment(&header[1..]);
    let (mut chomp, mut indent) = (None, None);
    for c in header.chars() {
        match c {
            '+' | '-' if chomp.is_none() => chomp = Some(c),
            '1'..='9' if indent.is_none() => indent = c.to_digit(10).map(|d| parent + d as usize),
            _ => return None,
        }
    }
    // A tab is text here, unless the document uses tabs for indent
    let is_empty = |line: &&Line| line.raw.bytes().all(|b| b == b' ');
    let column = |line: &Line| {
        let spaces = line.raw.bytes().take_while(|b| *b == b' ').count();
        if spaces > parent {
            spaces
        } else {
            line.indent
        }
    };
    let first = rest
        .iter()
        .find(|line| !is_empty(line))
        .filter(|line| column(line) > parent);
    // Without any text, all space is indent
    let indent = indent.or(first.map(column)).unwrap_or(usize::MAX);
    let mut lines: Vec<&str> = rest
        .iter()
        .take_while(|line| is_empty(line) || column(line) >= indent)
        .map(|line| line.raw.get(indent..).unwrap_or(""))
        .collect();
    let is_blank = |line: &&str| line.is_empty();
    let blank_end = lines.iter().rev().take_while(|line| is_blank(line)).count();
    lines.truncate(lines.len() - blank_end);

    let mut text = String::new();
    let mut blanks = 0;
    let mut previous_folds = false;
    for (i, line) in lines.iter().enumerate() {
        if line.is_empty() {
            blanks += 1;
            continue;
        }
        // Lines with more indent keep their line breaks
        let line_folds = folds && !line.starts_with(is_space);
        let breaks = match (i, blanks) {
            _ if i == blanks => blanks,
            (_, 0) if line_folds && previous_folds => {
                text.push(' ');
                0
            }
            _ if line_folds && previous_folds => blanks,
            _ => blanks + 1,
        };
        text.extend(std::iter::repeat_n('\n', breaks));
        text.push_str(line);
        (blanks, previous_folds) = (0, line_folds);
    }
    match chomp {
        Some('-') => {}
        Some(_) => {
            let end = blank_end + usize::from(!text.is_empty());
            text.extend(std::iter::repeat_n('\n', end));
        }
        None if text.is_empty() => {}
        None => text.push('\n'),
    }
    Some(text)
}

/// Removes a comment, which starts with a `#` after a space.
fn strip_comment(text: &str) -> &str {
    let comment = text
        .match_indices('#')
        .map(|(at, _)| at)
        .find(|at| text[..*at].ends_with(is_space) || *at == 0);
    text[..comment.unwrap_or(text.len())].trim_end_matches(is_space)
}

/// Joins text without quotes that continues on the lines below.
fn fold_plain<'a>(inline: &'a str, rest: &[Line]) -> Cow<'a, str> {
    let mut text = Cow::Borrowed(strip_comment(inline));
    if text.len() < inline.trim_end_matches(is_space).len() {
        return text;
    }
    let mut blanks = 0;
    for line in rest {
        if line.is_blank() {
            blanks += 1;
            continue;
        }
        let content = strip_comment(line.text);
        if content.is_empty() {
            break;
        }
        push_breaks(text.to_mut(), blanks);
        text.to_mut().push_str(content);
        blanks = 0;
        if content.len() < line.text.trim_end_matches(is_space).len() {
            break;
        }
    }
    text
}

/// Adds the space or line breaks that replace a line break in folded text.
fn push_breaks(text: &mut String, blank_lines: usize) {
    if blank_lines == 0 {
        text.push(' ');
    }
    text.extend(std::iter::repeat_n('\n', blank_lines));
}

fn scalar(text: &str) -> Value {
    typed_scalar(text).unwrap_or_else(|| Value::String(text.to_owned()))
}

fn typed_scalar(text: &str) -> Option<Value> {
    match text {
        "true" | "True" | "TRUE" => Some(Value::Bool(true)),
        "false" | "False" | "FALSE" => Some(Value::Bool(false)),
        "null" | "Null" | "NULL" | "~" => Some(Value::Null),
        _ => js_number(text).filter(|n| n.is_finite()).map(Value::Number),
    }
}

/// The YAML package uses the scalar's value as the object key. In particular,
/// an unquoted null key becomes the empty name, while `"null"` stays text.
pub fn plain_key(text: Cow<'_, str>) -> Cow<'_, str> {
    match typed_scalar(&text) {
        Some(Value::Null) => Cow::Borrowed(""),
        Some(value) => Cow::Owned(value.to_js_string()),
        None => text,
    }
}

/// Parses quoted text, `[lists]` and `{maps}`, which can span lines. Each
/// method returns `None` when the text is not valid.
struct Flow<'a> {
    source: &'a str,
    at: usize,
}

impl<'a> Flow<'a> {
    fn rest(&self) -> &'a str {
        &self.source[self.at..]
    }

    fn peek(&self) -> Option<u8> {
        self.source.as_bytes().get(self.at).copied()
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        self.at += usize::from(found);
        found
    }

    /// Skips space, line breaks and comments.
    fn skip(&mut self) {
        loop {
            let rest = self.rest().trim_start_matches([' ', '\t', '\n', '\r']);
            self.at = self.source.len() - rest.len();
            let before = self.source[..self.at].chars().next_back();
            let after_space = before.is_some_and(|c| c.is_ascii_whitespace());
            if !rest.starts_with('#') || !after_space {
                return;
            }
            self.at += rest.find('\n').unwrap_or(rest.len());
        }
    }

    fn at_end(&mut self) -> bool {
        self.skip();
        self.at == self.source.len()
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth >= MAX_DEPTH {
            return None;
        }
        match self.peek()? {
            b'"' | b'\'' => self.quoted().map(Value::String),
            b'[' => self.list(depth),
            b'{' => self.map(depth),
            _ => self.plain().map(|text| scalar(&text)),
        }
    }

    fn list(&mut self, depth: usize) -> Option<Value> {
        self.at += 1;
        let mut items = vec![];
        loop {
            self.skip();
            if self.eat(b']') {
                return Some(Value::Array(items));
            }
            let (explicit, empty) = self.key_prefix();
            let start = self.at;
            let quoted = matches!(self.peek(), Some(b'"' | b'\''));
            let mut item = if empty {
                Value::String(String::new())
            } else {
                self.value(depth + 1)?
            };
            let end = self.at;
            self.skip();
            // Both `[a: 1]` and `[? a]` contain a map.
            let has_value = self.eat_colon(quoted);
            if explicit || has_value {
                let key = match item {
                    Value::String(key) => key,
                    Value::Null => String::new(),
                    Value::Bool(_) | Value::Number(_) => item.to_js_string(),
                    Value::Array(_) | Value::Object(_) => self.source[start..end].to_owned(),
                };
                let value = if has_value {
                    self.map_value(depth)?
                } else {
                    Value::Null
                };
                item = Value::Object(vec![(key, value)]);
                self.skip();
            }
            items.push(item);
            if !self.eat(b',') && self.peek() != Some(b']') {
                return None;
            }
        }
    }

    fn map(&mut self, depth: usize) -> Option<Value> {
        self.at += 1;
        let mut fields: Vec<(String, Value)> = vec![];
        loop {
            self.skip();
            if self.eat(b'}') {
                return Some(Value::Object(fields));
            }
            let (_, empty) = self.key_prefix();
            let quoted = matches!(self.peek(), Some(b'"' | b'\''));
            let key = if empty {
                String::new()
            } else if quoted {
                self.quoted()?
            } else {
                plain_key(Cow::Owned(self.plain()?)).into_owned()
            };
            self.skip();
            let value = if self.eat_colon(quoted) {
                self.map_value(depth)?
            } else {
                Value::Null
            };
            if !fields.iter().any(|(k, _)| *k == key) {
                fields.push((key, value));
            }
            self.skip();
            if !self.eat(b',') && self.peek() != Some(b'}') {
                return None;
            }
        }
    }

    /// Returns whether the key is explicit and whether it is empty. The `?`
    /// starts a key in `? name`, but belongs to the name in `?name`.
    fn key_prefix(&mut self) -> (bool, bool) {
        let explicit = self.peek() == Some(b'?') && self.ends_plain(self.at);
        if explicit {
            self.at += 1;
            self.skip();
        }
        let empty = match self.peek() {
            Some(b':') => self.ends_plain(self.at),
            Some(b',' | b']' | b'}') => explicit,
            _ => false,
        };
        (explicit, empty)
    }

    /// Skips the colon after a key. Only a quoted key can have a value right
    /// after the colon, as in JSON.
    fn eat_colon(&mut self, quoted: bool) -> bool {
        self.rest().starts_with(':') && (quoted || self.ends_plain(self.at)) && self.eat(b':')
    }

    fn map_value(&mut self, depth: usize) -> Option<Value> {
        self.skip();
        match self.peek()? {
            b',' | b'}' | b']' => Some(Value::Null),
            _ => self.value(depth + 1),
        }
    }

    /// Reports whether the colon at `at` ends text without quotes.
    fn ends_plain(&self, at: usize) -> bool {
        matches!(
            self.source.as_bytes().get(at + 1),
            None | Some(b' ' | b'\t' | b'\n' | b'\r' | b',' | b'[' | b']' | b'{' | b'}')
        )
    }

    fn plain(&mut self) -> Option<String> {
        let start = self.at;
        if b"[]{},#&*!|>%@`\"'".contains(&self.peek()?) {
            return None;
        }
        let bytes = self.source.as_bytes();
        while let Some(byte) = self.peek() {
            match byte {
                b',' | b'[' | b']' | b'{' | b'}' => break,
                b':' if self.ends_plain(self.at) => break,
                b'#' if matches!(bytes[self.at - 1], b' ' | b'\t' | b'\n') => break,
                _ => self.at += 1,
            }
        }
        let text = &self.source[start..self.at];
        (!text.is_empty()).then(|| fold_lines(text.trim_end_matches([' ', '\t', '\n', '\r'])))
    }

    fn quoted(&mut self) -> Option<String> {
        let quote = self.peek()?;
        self.at += 1;
        let start = self.at;
        loop {
            match self.peek()? {
                b'\\' if quote == b'"' => self.at += 2,
                byte if byte != quote => self.at += 1,
                _ if quote == b'\'' && self.rest().starts_with("''") => self.at += 2,
                _ => break,
            }
        }
        let text = &self.source[start..self.at];
        self.at += 1;
        if quote == b'"' {
            return Some(unescape(text));
        }
        Some(fold_lines(text).replace("''", "'"))
    }
}

/// Joins the lines of text, where blank lines become line breaks.
fn fold_lines(text: &str) -> String {
    let mut lines = text.split('\n');
    let first = lines.next().unwrap_or("");
    let Some(mut line) = lines.next() else {
        return first.to_owned();
    };
    const SPACE: [char; 3] = [' ', '\t', '\r'];
    let mut out = first.trim_end_matches(SPACE).to_owned();
    let mut blanks = 0;
    loop {
        let next = lines.next();
        let start = line.trim_start_matches(SPACE);
        if next.is_some() && start.is_empty() {
            blanks += 1;
        } else {
            push_breaks(&mut out, blanks);
            blanks = 0;
            out.push_str(match next {
                Some(_) => start.trim_end_matches(SPACE),
                None => start,
            });
        }
        match next {
            Some(next) => line = next,
            None => return out,
        }
    }
}

/// Replaces the escapes of double-quoted text and folds its lines. Unknown
/// escapes, such as in `"C:\Users"`, are kept.
fn unescape(text: &str) -> String {
    if !text.contains('\\') {
        return fold_lines(text);
    }
    const SPACE: [char; 3] = [' ', '\t', '\r'];
    let mut out = String::with_capacity(text.len());
    // Folding removes space around a line break, but not escaped space
    let mut kept = 0;
    let mut rest = text;
    while let Some(at) = rest.find(['\\', '\n']) {
        out.push_str(&rest[..at]);
        let is_break = rest[at..].starts_with('\n');
        rest = &rest[at + 1..];
        let escaped_break = rest.strip_prefix("\r\n").or(rest.strip_prefix('\n'));
        if is_break || escaped_break.is_some() {
            if is_break {
                let end = out[kept..].trim_end_matches(SPACE).len();
                out.truncate(kept + end);
            } else {
                rest = escaped_break.unwrap_or(rest);
            }
            let mut blanks = 0;
            rest = rest.trim_start_matches(SPACE);
            while let Some(next) = rest.strip_prefix('\n') {
                blanks += 1;
                rest = next.trim_start_matches(SPACE);
            }
            if is_break || blanks > 0 {
                push_breaks(&mut out, blanks);
            }
        } else {
            let (c, length) = escape(rest).unwrap_or(('\\', 0));
            out.push(c);
            rest = &rest[length..];
        }
        kept = out.len();
    }
    out.push_str(rest);
    out
}

/// Parses the text after a backslash, and returns its length too.
fn escape(text: &str) -> Option<(char, usize)> {
    let c = text.chars().next()?;
    let value = match c {
        'n' => '\n',
        't' | '\t' => '\t',
        'r' => '\r',
        '"' | '\\' | '/' | ' ' => c,
        '0' => '\0',
        'a' => '\u{7}',
        'b' => '\u{8}',
        'v' => '\u{b}',
        'f' => '\u{c}',
        'e' => '\u{1b}',
        'N' => '\u{85}',
        '_' => '\u{a0}',
        'L' => '\u{2028}',
        'P' => '\u{2029}',
        _ => return hex_escape(text),
    };
    Some((value, 1))
}

/// Parses `x41`, `u0041` or `U00000041`, and returns its length too. Two `u`
/// escapes can make one character, as in JSON.
fn hex_escape(text: &str) -> Option<(char, usize)> {
    let digits = match text.as_bytes().first()? {
        b'x' => 2,
        b'u' => 4,
        b'U' => 8,
        _ => return None,
    };
    let code = |text: &str| {
        let hex = text.get(1..=digits)?;
        hex.bytes().all(|b| b.is_ascii_hexdigit()).then_some(())?;
        u32::from_str_radix(hex, 16).ok()
    };
    let first = code(text)?;
    if let (4, 0xd800..0xdc00) = (digits, first) {
        let second = text[5..].strip_prefix('\\').filter(|s| s.starts_with('u'));
        let second = second
            .and_then(code)
            .filter(|c| (0xdc00..0xe000).contains(c))?;
        let c = 0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00);
        return Some((char::from_u32(c)?, 11));
    }
    Some((char::from_u32(first)?, digits + 1))
}
