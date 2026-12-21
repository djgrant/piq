//! Path patterns such as `{year}/{date}< {time}> - {slug}.md`.

use crate::unicode::compose;
use crate::Error;
use memchr::memmem;
use regex::Regex;
use regex_syntax::hir::{Class, Hir, HirKind};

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
    Param {
        /// Set only for params that a scan tests. Variants that differ only in
        /// their other params are then equal, and can be merged
        index: Option<usize>,
        /// The only value that a scan accepts for the param, if there is one
        exact: Option<String>,
        /// Whether the param has its own regex. This is always false in
        /// segments without a tested param, so that more variants are equal
        constrained: bool,
    },
}

/// What a directory's name says about the params in its segment.
#[derive(Debug, PartialEq)]
pub enum Values<'a> {
    /// The index and value of each tested param in the segment. The params'
    /// own regexes are not run, so they may still reject the values
    Known(Vec<(usize, &'a str)>),
    /// The segment has several params, and the regex of at least one of them
    /// affects where they end
    Unknown,
    /// The segment cannot match the name
    NoMatch,
}

#[derive(Clone)]
pub struct PathPattern {
    chunks: Vec<Chunk>,
    pub params: Vec<String>,
    /// Set when a param has its own regex, which the direct matcher cannot run
    regex: Option<Regex>,
    /// Whether a param may match the names of several directories. This needs a
    /// param whose own regex may match `/`, and an optional part that contains
    /// a `/`. Without the optional part, every path that is listed has as many
    /// `/` as the pattern's text, so there is none left for a param to match
    pub crosses_directories: bool,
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
        let param_has_slash = chunks
            .iter()
            .flat_map(|c| &c.parts)
            .any(|p| matches!(p, Part::Param { constraint: Some(c), .. } if may_match_slash(c)));
        let optional_has_slash = chunks.iter().filter(|c| c.optional).any(|c| {
            c.parts
                .iter()
                .any(|p| matches!(p, Part::Literal(s) if s.contains('/')))
        });
        let crosses_directories = param_has_slash && optional_has_slash;
        let regex = constrained
            .then(|| Regex::new(&to_regex(&chunks)).map_err(|e| Error::new(e.to_string())))
            .transpose()?;
        Ok(Self {
            chunks,
            params,
            regex,
            crosses_directories,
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
    /// `tested` marks the params whose values a scan tests.
    pub fn variants(&self, exact: &[Option<String>], tested: &[bool]) -> Vec<Vec<Segment>> {
        let mut variants: Vec<Vec<Token>> = vec![vec![]];
        for chunk in &self.chunks {
            let tokens: Vec<Token> = chunk
                .parts
                .iter()
                .map(|p| match p {
                    Part::Literal(s) => Token::Literal(s.clone()),
                    Part::Param { index, constraint } => Token::Param {
                        index: tested[*index].then_some(*index),
                        exact: exact[*index].clone(),
                        constrained: constraint.is_some(),
                    },
                })
                .collect();
            let omitted = if chunk.optional {
                variants.clone()
            } else {
                vec![]
            };
            for variant in &mut variants {
                variant.extend(tokens.iter().cloned());
            }
            variants.extend(omitted);
        }
        let mut result: Vec<Vec<Segment>> = vec![];
        for variant in variants {
            let mut segments = split_segments(variant);
            for segment in &mut segments {
                if segment.params().next().is_none() {
                    segment.forget_regexes();
                }
            }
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

/// Reports whether a param's own regex may match text that contains `/`. This is
/// true when `/` is in any literal or class of the regex, even if no match can
/// use it, and when the regex cannot be parsed.
fn may_match_slash(constraint: &str) -> bool {
    fn has_slash(hir: &Hir) -> bool {
        match hir.kind() {
            HirKind::Empty | HirKind::Look(_) => false,
            HirKind::Literal(literal) => literal.0.contains(&b'/'),
            HirKind::Class(Class::Unicode(class)) => class
                .ranges()
                .iter()
                .any(|r| r.start() <= '/' && '/' <= r.end()),
            HirKind::Class(Class::Bytes(class)) => class
                .ranges()
                .iter()
                .any(|r| r.start() <= b'/' && b'/' <= r.end()),
            HirKind::Repetition(repetition) => has_slash(&repetition.sub),
            HirKind::Capture(capture) => has_slash(&capture.sub),
            HirKind::Concat(hirs) | HirKind::Alternation(hirs) => hirs.iter().any(has_slash),
        }
    }
    regex_syntax::parse(constraint).map_or(true, |hir| has_slash(&hir))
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
            token @ Token::Param { .. } => push(&mut segments, token),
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
        matches!(self.0.as_slice(), [Token::Param { exact: None, .. }])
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
            [Token::Literal(s)] | [Token::Param { exact: Some(s), .. }] => Some(s),
            _ => None,
        }
    }

    /// Returns the indexes of the tested params in the segment.
    pub fn params(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().filter_map(|token| match token {
            Token::Param { index, .. } => *index,
            Token::Literal(_) => None,
        })
    }

    /// Clears `constrained`, so that segments that differ only in it are equal.
    fn forget_regexes(&mut self) {
        for token in &mut self.0 {
            if let Token::Param { constrained, .. } = token {
                *constrained = false;
            }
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
        fn text(token: Option<&Token>) -> Option<&str> {
            match token? {
                Token::Literal(s) => Some(s),
                Token::Param { exact, .. } => exact.as_deref(),
            }
        }
        if let Some(s) = text(first) {
            if !name.starts_with(s) {
                return false;
            }
        }
        text(self.0.last()).is_none_or(|s| name.ends_with(s))
    }

    /// Finds the values of the tested params in this segment, from the composed
    /// name of a directory. They are the values that [`PathPattern::captures`]
    /// gives when it matches a path through the directory with this variant.
    ///
    /// Do not use this when [`PathPattern::crosses_directories`] is set, as the
    /// rest of the path can then change where the params end.
    pub fn values<'a>(&self, name: &'a str) -> Values<'a> {
        // `variants` clears `constrained` in these segments, so a param that can
        // be empty looks like one that cannot, and `NoMatch` could be wrong
        if self.params().next().is_none() {
            return Values::Known(vec![]);
        }
        let mut params = 0;
        let mut regex = false;
        for token in &self.0 {
            if let Token::Param { constrained, .. } = token {
                params += 1;
                regex |= constrained;
            }
        }
        // A regex can make a param longer than the shortest text that
        // `match_tokens` finds. That only matters when there is another param,
        // as the text around a single param decides where it ends
        if params > 1 && regex {
            return Values::Unknown;
        }
        let mut found = vec![];
        if match_tokens(&self.0, name, 0, &mut found) {
            Values::Known(found)
        } else {
            Values::NoMatch
        }
    }
}

/// Matches tokens against the whole of `name` from `at`, and adds the index and
/// value of each tested param to `found`. Like [`PathPattern::captures`], each
/// param takes the shortest text that lets the rest match. The params' own
/// regexes and exact values are not checked.
fn match_tokens<'a>(
    tokens: &[Token],
    name: &'a str,
    at: usize,
    found: &mut Vec<(usize, &'a str)>,
) -> bool {
    let Some((token, rest)) = tokens.split_first() else {
        return at == name.len();
    };
    match token {
        Token::Literal(s) => {
            name[at..].starts_with(s.as_str()) && match_tokens(rest, name, at + s.len(), found)
        }
        Token::Param {
            index, constrained, ..
        } => {
            // A param without its own regex cannot be empty
            let empty = constrained.then_some(at);
            let ends = name[at..]
                .char_indices()
                .map(|(i, c)| at + i + c.len_utf8());
            for end in empty.into_iter().chain(ends) {
                let len = found.len();
                found.extend(index.map(|index| (index, &name[at..end])));
                if match_tokens(rest, name, end, found) {
                    return true;
                }
                found.truncate(len);
            }
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PathPattern, Values};

    /// Returns what a directory's name says about the params of the first segment.
    fn values<'a>(pattern: &str, name: &'a str) -> Values<'a> {
        let pattern = PathPattern::parse(pattern).unwrap();
        let params = pattern.params.len();
        let variants = pattern.variants(&vec![None; params], &vec![true; params]);
        variants[0][0].values(name)
    }

    #[test]
    fn directory_names_give_the_values_that_paths_do() {
        for (pattern, name) in [
            ("box-{box}/{slug}.md", "box-INBOX"),
            ("{a}-{b}/{slug}.md", "x-y-z"),
            ("{a}-{b}-{c}/{slug}.md", "x--y-z"),
            ("{date}< {time}>/{slug}.md", "a b c"),
            ("{year:[0-9]+}/{slug}.md", "2024"),
            ("v{n:[0-9]*}/{slug}.md", "v"),
        ] {
            let path = format!("{name}/slug.md");
            let pattern_value = PathPattern::parse(pattern).unwrap();
            let captures = pattern_value.captures(&path).unwrap();
            let Values::Known(values) = values(pattern, name) else {
                panic!("{pattern} {name}");
            };
            for (index, value) in values {
                let (start, end) = captures[index].unwrap();
                assert_eq!(
                    value,
                    &path[start as usize..end as usize],
                    "{pattern} {name}"
                );
            }
        }
    }

    #[test]
    fn some_directory_names_do_not_decide_the_values() {
        assert_eq!(values("box-{box}/{slug}.md", "box-"), Values::NoMatch);
        assert_eq!(values("{a}-{b}/{slug}.md", "x-"), Values::NoMatch);
        // The regex of a param decides where it ends
        assert_eq!(values("{a:x+}{b}/{slug}.md", "xxy"), Values::Unknown);
    }

    #[test]
    fn variants_merge_unless_a_scan_tells_their_params_apart() {
        let pattern = PathPattern::parse("<{a}/><{b:[0-9]+}/>{slug}.md").unwrap();
        let variants = |tested: &[bool]| pattern.variants(&[None, None, None], tested).len();
        assert_eq!(variants(&[false, false, false]), 3);
        assert_eq!(variants(&[true, false, false]), 4);
    }

    #[test]
    fn some_regexes_let_a_param_take_several_directories() {
        for (pattern, crosses) in [
            ("{year}/{slug}.md", false),
            ("{year:[0-9]+}/{slug}.md", false),
            ("{kind:(a|b)(-b)?}/{slug}.md", false),
            // Without an optional directory, every `/` in a path is one of the
            // pattern's
            ("{a:.+}/{slug}.md", false),
            ("{year}/{subject:.+}.md", false),
            ("{year}/{slug:[^.]+}<-{n}>.md", false),
            ("<{a}/>{slug}.md", false),
            ("{a:.+}</{b}>/{slug}.md", true),
            ("<{b}/>{a:[^-]+}/{slug}.md", true),
            ("{a:x|y/z}</{b}>/{slug}.md", true),
        ] {
            let crosses_directories = PathPattern::parse(pattern).unwrap().crosses_directories;
            assert_eq!(crosses_directories, crosses, "{pattern}");
        }
    }
}
