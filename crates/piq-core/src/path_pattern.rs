//! Path patterns such as `{year}/{date}< {time}> - {slug}.md`.

use crate::unicode::compose;
use crate::Error;
use memchr::memmem;
use regex::Regex;

#[derive(Debug, Clone)]
enum Part {
    Literal(String),
    Param {
        index: usize,
        constraint: Option<String>,
    },
}

#[derive(Debug, Clone)]
struct Chunk {
    optional: bool,
    parts: Vec<Part>,
}

/// The byte range of each param in a path. `None` for params in an optional
/// segment that the path does not have.
pub type Captures = Vec<Option<(u32, u32)>>;

/// One path segment of a pattern, used to test a single directory entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment(Vec<Token>);

#[derive(Debug, Clone, PartialEq)]
enum Token {
    /// Text from the pattern
    Literal(String),
    /// The only value that a scan accepts for a param
    Exact(String),
    Any,
}

#[derive(Clone)]
pub struct PathPattern {
    chunks: Vec<Chunk>,
    pub params: Vec<String>,
    /// Set when a param has its own regex, which the direct matcher cannot run
    regex: Option<Regex>,
}

impl PathPattern {
    pub fn parse(pattern: &str) -> Result<Self, Error> {
        let pattern = &*compose(pattern);
        let mut params = vec![];
        let mut chunks = vec![];
        let mut rest = pattern;
        while !rest.is_empty() {
            let open = rest.find('<').unwrap_or(rest.len());
            if open > 0 {
                chunks.push(Chunk {
                    optional: false,
                    parts: parse_parts(&rest[..open], &mut params),
                });
            }
            if open == rest.len() {
                break;
            }
            let close = rest[open..].find('>').ok_or_else(|| {
                Error::new(format!("Unclosed optional segment in pattern: {pattern}"))
            })? + open;
            let inner = &rest[open + 1..close];
            if inner.contains('<') {
                return Err(Error::new(format!(
                    "Nested optional segments are not supported: {pattern}"
                )));
            }
            chunks.push(Chunk {
                optional: true,
                parts: parse_parts(inner, &mut params),
            });
            rest = &rest[close + 1..];
        }
        let constrained = chunks.iter().flat_map(|c| &c.parts).any(|p| {
            matches!(
                p,
                Part::Param {
                    constraint: Some(_),
                    ..
                }
            )
        });
        let regex = constrained
            .then(|| Regex::new(&to_regex(&chunks)).map_err(|e| Error::new(e.to_string())))
            .transpose()?;
        Ok(Self {
            chunks,
            params,
            regex,
        })
    }

    /// Matches a composed path relative to the base, returning the span of each param.
    pub fn captures(&self, path: &str) -> Option<Captures> {
        if let Some(regex) = &self.regex {
            let found = regex.captures(path)?;
            return Some(
                (0..self.params.len())
                    .map(|i| {
                        found
                            .name(&group_name(i))
                            .map(|m| (m.start() as u32, m.end() as u32))
                    })
                    .collect(),
            );
        }
        let mut captures = vec![None; self.params.len()];
        self.match_chunk(0, path, 0, &mut captures)
            .then_some(captures)
    }

    fn match_chunk(&self, chunk: usize, path: &str, at: usize, captures: &mut Captures) -> bool {
        let Some(c) = self.chunks.get(chunk) else {
            return at == path.len();
        };
        if self.match_parts(chunk, 0, path, at, captures) {
            return true;
        }
        if !c.optional {
            return false;
        }
        for part in &c.parts {
            if let Part::Param { index, .. } = part {
                captures[*index] = None;
            }
        }
        self.match_chunk(chunk + 1, path, at, captures)
    }

    /// Params take the shortest text that lets the rest of the pattern match,
    /// like the non-greedy groups in the equivalent regex.
    fn match_parts(
        &self,
        chunk: usize,
        part: usize,
        path: &str,
        at: usize,
        captures: &mut Captures,
    ) -> bool {
        let parts = &self.chunks[chunk].parts;
        match parts.get(part) {
            None => self.match_chunk(chunk + 1, path, at, captures),
            Some(Part::Literal(s)) => {
                path.as_bytes()[at..].starts_with(s.as_bytes())
                    && self.match_parts(chunk, part + 1, path, at + s.len(), captures)
            }
            Some(Part::Param { index, .. }) => {
                let segment = &path[at..];
                let limit = segment.find('/').unwrap_or(segment.len());
                let mut try_end = |len: usize| {
                    captures[*index] = Some((at as u32, (at + len) as u32));
                    self.match_parts(chunk, part + 1, path, at + len, captures)
                };
                if let Some(Part::Literal(next)) = parts.get(part + 1) {
                    // Only positions where the next literal occurs can match
                    for len in memmem::find_iter(segment.as_bytes(), next.as_bytes()) {
                        if len > limit {
                            return false;
                        }
                        if len > 0 && try_end(len) {
                            return true;
                        }
                    }
                    return false;
                }
                segment[..limit]
                    .char_indices()
                    .map(|(i, c)| i + c.len_utf8())
                    .any(try_end)
            }
        }
    }

    /// Returns the path segments of every way to include or omit the optional
    /// segments. `exact` gives params whose value is already known, and
    /// `required` marks params the path must have.
    pub fn variants(&self, exact: &[Option<String>], required: &[bool]) -> Vec<Vec<Segment>> {
        let mut variants: Vec<Vec<Token>> = vec![vec![]];
        for chunk in &self.chunks {
            let tokens: Vec<Token> = chunk
                .parts
                .iter()
                .map(|p| match p {
                    Part::Literal(s) => Token::Literal(s.clone()),
                    Part::Param { index, .. } => {
                        exact[*index].clone().map_or(Token::Any, Token::Exact)
                    }
                })
                .collect();
            let omittable = chunk.optional
                && !chunk
                    .parts
                    .iter()
                    .any(|p| matches!(p, Part::Param { index, .. } if required[*index]));
            let omitted = if omittable { variants.clone() } else { vec![] };
            for variant in &mut variants {
                variant.extend(tokens.iter().cloned());
            }
            variants.extend(omitted);
        }
        let mut result: Vec<Vec<Segment>> = vec![];
        for variant in variants {
            let segments = split_segments(variant);
            if !result.contains(&segments) {
                result.push(segments);
            }
        }
        result
    }
}

fn parse_parts(text: &str, params: &mut Vec<String>) -> Vec<Part> {
    let mut parts = vec![];
    let mut literal_start = 0;
    let mut at = 0;
    while let Some(open) = text[at..].find('{').map(|i| at + i) {
        // Other uses of braces are literal text
        let Some((name, constraint, end)) = parse_placeholder(&text[open..]) else {
            at = open + 1;
            continue;
        };
        if open > literal_start {
            parts.push(Part::Literal(text[literal_start..open].to_owned()));
        }
        parts.push(Part::Param {
            index: params.len(),
            constraint: constraint.map(|c| c.trim().to_owned()),
        });
        params.push(name.to_owned());
        at = open + end;
        literal_start = at;
    }
    if literal_start < text.len() {
        parts.push(Part::Literal(text[literal_start..].to_owned()));
    }
    parts
}

/// Parses `{name}` or `{name:constraint}` at the start of the text, and returns
/// where it ends.
fn parse_placeholder(text: &str) -> Option<(&str, Option<&str>, usize)> {
    let close = text.find('}')?;
    let inner = &text[1..close];
    let (name, constraint) = match inner.split_once(':') {
        Some((name, constraint)) => (name, Some(constraint)),
        None => (inner, None),
    };
    let valid_name = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let valid = valid_name && constraint.is_none_or(|c| !c.is_empty() && !c.contains('{'));
    valid.then_some((name, constraint, close + 1))
}

/// Names a param's group. Groups inside a param's own regex would shift
/// numbers, and param names can repeat.
fn group_name(param: usize) -> String {
    format!("__param{param}")
}

fn to_regex(chunks: &[Chunk]) -> String {
    let mut out = String::from("^");
    for chunk in chunks {
        if chunk.optional {
            out.push_str("(?:");
        }
        for part in &chunk.parts {
            match part {
                Part::Literal(s) => out.push_str(&regex::escape(s)),
                Part::Param { index, constraint } => {
                    out.push_str(&format!("(?<{}>", group_name(*index)));
                    out.push_str(constraint.as_deref().unwrap_or("[^/]+?"));
                    out.push(')');
                }
            }
        }
        if chunk.optional {
            out.push_str(")?");
        }
    }
    out.push('$');
    out
}

fn split_segments(tokens: Vec<Token>) -> Vec<Segment> {
    let mut segments = vec![Segment(vec![])];
    let push = |segments: &mut Vec<Segment>, token: Token| {
        let tokens = &mut segments.last_mut().expect("never empty").0;
        match (tokens.last_mut(), token) {
            (Some(Token::Literal(a)), Token::Literal(b)) => a.push_str(&b),
            (_, token) => tokens.push(token),
        }
    };
    for token in tokens {
        match token {
            token @ (Token::Any | Token::Exact(_)) => push(&mut segments, token),
            Token::Literal(s) => {
                for (i, piece) in s.split('/').enumerate() {
                    if i > 0 {
                        segments.push(Segment(vec![]));
                    }
                    if !piece.is_empty() {
                        push(&mut segments, Token::Literal(piece.to_owned()));
                    }
                }
            }
        }
    }
    segments
}

impl Segment {
    /// Reports whether one param makes up the whole segment.
    pub fn is_any(&self) -> bool {
        self.0 == [Token::Any]
    }

    /// Returns the name when the pattern has no params here. Leaves out names
    /// with accents, as the file can have another form of them.
    pub fn literal(&self) -> Option<&str> {
        match self.0.as_slice() {
            [Token::Literal(s)] if s.is_ascii() => Some(s),
            _ => None,
        }
    }

    /// Returns the name when only one name can match.
    pub fn known(&self) -> Option<&str> {
        match self.0.as_slice() {
            [Token::Literal(s) | Token::Exact(s)] => Some(s),
            _ => None,
        }
    }

    /// Tests a directory entry's composed name. This can accept names the full pattern
    /// rejects, so matching paths still need [`PathPattern::captures`].
    pub fn may_match(&self, name: &str) -> bool {
        let first = self.0.first();
        // Hidden entries only match when the pattern itself starts with the
        // dot. A scan for a hidden name must not add rows
        if name.starts_with('.') && !matches!(first, Some(Token::Literal(_))) {
            return false;
        }
        if let Some(known) = self.known() {
            return name == known;
        }
        if let Some(Token::Literal(s) | Token::Exact(s)) = first {
            if !name.starts_with(s.as_str()) {
                return false;
            }
        }
        match self.0.last() {
            Some(Token::Literal(s) | Token::Exact(s)) => name.ends_with(s.as_str()),
            _ => true,
        }
    }
}
